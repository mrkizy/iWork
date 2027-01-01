//! 只测量建立会话时能明确归属给外部进程的等待。见决策 0066。
use serde_json::Value;
use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};

const TARGET: &str = "iwork_agent_acp::wake";

pub(super) fn enabled() -> bool {
    tracing::enabled!(target: TARGET, tracing::Level::DEBUG)
}

pub(super) fn record(connection: u64, stage: &'static str, wait_us: u64) {
    tracing::debug!(target: TARGET, connection, stage, wait_us, "ACP answer timing");
}

// 只在诊断开启时分配。读写任务共享，锁内没有异步操作。
pub(super) struct Meter(Option<Box<Probe>>);

#[derive(Default)]
pub(super) struct Probe(Mutex<Setup>);

impl Default for Meter {
    fn default() -> Self {
        Self(enabled().then(Box::default))
    }
}

impl Meter {
    pub(super) fn setup(&self, live: &AtomicBool) -> Option<&Probe> {
        self.0.as_deref().filter(|_| !live.load(Ordering::Acquire))
    }
}

type Window = (Instant, Instant);

pub(super) async fn first_byte<R: AsyncRead + Unpin>(
    reader: &mut BufReader<R>,
) -> std::io::Result<Window> {
    let from = Instant::now();
    if !reader.buffer().is_empty() {
        return Ok((from, from));
    }
    reader.fill_buf().await?;
    Ok((from, Instant::now()))
}

struct Request {
    id: Value,
    stage: &'static str,
    flushed: Instant,
    waited: Duration,
}

#[derive(Default)]
struct Setup {
    // open() 串行请求，适配器可同时反向调用多个 MCP 方法。
    request: Option<Request>,
    serving: HashSet<Value>,
}

impl Setup {
    fn sent(&mut self, message: &Value, at: Instant) {
        let Some(id) = message.get("id") else { return };
        let stage = match message["method"].as_str() {
            Some("initialize") => "initialize",
            Some("session/new") => "new",
            Some("session/resume") => "resume",
            Some("session/set_config_option") => "option",
            Some(_) => return,
            None => {
                if self.serving.remove(id)
                    && let Some(r) = &mut self.request
                {
                    r.flushed = at;
                }
                return;
            }
        };
        self.request = Some(Request {
            id: id.clone(),
            stage,
            flushed: at,
            waited: Duration::ZERO,
        });
    }

    fn received(&mut self, message: &Value, (from, to): Window) -> Option<(&'static str, u64)> {
        if self.serving.is_empty()
            && let Some(r) = &mut self.request
        {
            r.waited += to.saturating_duration_since(from.max(r.flushed));
        }
        let id = message.get("id")?;
        if message.get("method").is_some() {
            self.serving.insert(id.clone());
            return None;
        }
        if &self.request.as_ref()?.id != id {
            return None;
        }
        let r = self.request.take()?;
        message.get("result")?;
        Some((r.stage, r.waited.as_micros() as u64))
    }
}

impl Probe {
    pub(super) fn outgoing(&self, line: &str) {
        match (self.0.lock(), serde_json::from_str(line)) {
            (Ok(mut setup), Ok(message)) => setup.sent(&message, Instant::now()),
            _ => tracing::warn!(target: TARGET, "cannot time ACP request"),
        }
    }

    pub(super) fn incoming(&self, connection: u64, msg: &Value, window: Window) {
        let Ok(mut setup) = self.0.lock() else {
            tracing::warn!(target: TARGET, "cannot time ACP response");
            return;
        };
        if let Some((stage, wait_us)) = setup.received(msg, window) {
            record(connection, stage, wait_us);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn time(base: Instant, us: u64) -> Instant {
        base + Duration::from_micros(us)
    }

    #[tokio::test]
    async fn ac19_reading_the_clock_never_consumes_buffered_data_or_swallows_errors() {
        use tokio::io::AsyncBufReadExt;
        let mut reader = BufReader::new(&b"a\nb\n"[..]);
        let (from, to) = first_byte(&mut reader).await.unwrap();
        assert!(to >= from);
        let mut text = String::new();
        reader.read_line(&mut text).await.unwrap();
        let (from, to) = first_byte(&mut reader).await.unwrap();
        assert_eq!(from, to);
        reader.read_line(&mut text).await.unwrap();
        assert_eq!(text, "a\nb\n");
        use std::io::{ErrorKind, Result};
        use std::task::{Context, Poll};
        struct Broken;
        impl AsyncRead for Broken {
            fn poll_read(
                self: std::pin::Pin<&mut Self>,
                _: &mut Context<'_>,
                _: &mut tokio::io::ReadBuf<'_>,
            ) -> Poll<Result<()>> {
                Poll::Ready(Err(ErrorKind::BrokenPipe.into()))
            }
        }
        let error = first_byte(&mut BufReader::new(Broken)).await.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::BrokenPipe);
    }

    #[test]
    fn ac19_live_output_and_disabled_probes_skip_setup() {
        let live = AtomicBool::new(false);
        assert!(Meter(None).setup(&live).is_none());
        let meter = Meter(Some(Box::default()));
        assert!(meter.setup(&live).is_some());
        live.store(true, Ordering::Release);
        assert!(meter.setup(&live).is_none());
    }

    #[test]
    fn ac19_simultaneous_mcp_requests_wait_for_the_last_reply() {
        let mut setup = Setup::default();
        let base = Instant::now();
        let at = |us| time(base, us);
        setup.sent(&json!({"method":"session/new","id":1}), base);
        setup.received(&json!({"method":"mcp/message","id":2}), (at(0), at(3)));
        setup.received(&json!({"method":"mcp/message","id":3}), (at(3), at(6)));
        setup.sent(&json!({"id":3,"result":{}}), at(9));
        setup.received(&json!({"method":"notice"}), (at(6), at(15)));
        setup.sent(&json!({"id":2,"result":{}}), at(18));
        assert_eq!(
            setup.received(&json!({"id":1,"result":{}}), (at(15), at(20))),
            Some(("new", 5))
        );
    }

    #[test]
    fn ac19_wait_intersects_empty_pipe_waits_with_a_successful_request() {
        let mut setup = Setup::default();
        let base = Instant::now();
        let at = |us| time(base, us);
        setup.sent(&json!({"method":"session/resume","id":1}), at(10));
        // 读端先在等。收到通知后，iWork 花 5 微秒处理，不能扣掉。
        assert_eq!(
            setup.received(&json!({"method":"update"}), (at(0), at(30))),
            None
        );
        // 双向请求的 ID 空间互相独立。其间不能扣掉 iWork 应答 MCP 的时间。
        let call = json!({"id":1,"method":"mcp/message","params":"private"});
        assert_eq!(setup.received(&call, (at(35), at(40))), None);
        setup.sent(&json!({"id":7,"result":null}), at(42));
        setup.received(&json!({"method":"other"}), (at(41), at(55)));
        setup.sent(&json!({"id":1,"result":null}), at(65));
        let reply = json!({"id":1,"result":{"private":true}});
        assert_eq!(
            setup.received(&reply, (at(56), at(70))),
            Some(("resume", 30))
        );
        assert_eq!(setup.received(&reply, (at(71), at(90))), None);
    }

    #[test]
    fn ac19_ignore_unrelated_failed_and_non_setup_messages() {
        let base = Instant::now();
        let mut setup = Setup::default();
        let reply = json!({"id":"private","result":{}});
        let read = (base, time(base, 9));
        for method in ["session/prompt", "private", "session/cancel"] {
            setup.sent(&json!({"method":method,"id":"private"}), base);
            assert_eq!(setup.received(&reply, read), None);
        }
        setup.sent(&json!({"method":"session/new","id":1}), base);
        assert_eq!(setup.received(&reply, read), None);
        assert_eq!(setup.received(&json!({"id":1,"error":{}}), read), None);
        assert_eq!(setup.received(&json!({"id":1,"result":{}}), read), None);
    }

    #[test]
    fn ac19_only_counts_each_setup_stage_once_and_never_before_flush() {
        let base = Instant::now();
        let mut setup = Setup::default();
        for (method, stage) in [
            ("initialize", "initialize"),
            ("session/new", "new"),
            ("session/set_config_option", "option"),
        ] {
            setup.sent(&json!({"method":method, "id":"private"}), time(base, 25));
            let msg = json!({"id":"private","result":null});
            assert_eq!(
                setup.received(&msg, (base, time(base, 20))),
                Some((stage, 0))
            );
        }
    }
}
