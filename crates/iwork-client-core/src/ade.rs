//! 桌面客户端共享同一条认证连接。命令回执从不直接修改视图，重连从一致快照和其后的事件恢复。
use crate::{AppDialer, DesktopParts, DialError, Dialer};
use iwork_ipc::client::{Client, Incoming, IncomingItem};
use iwork_proto::pb;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Mutex, watch};

pub const FRAME: Duration = Duration::from_millis(16);
const CHUNK: usize = 1024 * 1024;
pub const LIMIT: usize = 20 * CHUNK;
pub type Result<T> = std::result::Result<T, Value>;
pub fn fault(text: impl ToString) -> Value {
    json!({"code":"UNAVAILABLE","message":text.to_string(),"retryable":true,"details":{}})
}
fn failure(e: pb::Error) -> Value {
    json!({"code":e.code().as_str_name(),"message":e.message,"retryable":e.retryable,"details":e.details})
}
fn describe(e: DialError) -> String {
    match e {
        DialError::Environment(m) => m,
        DialError::Connect(e) => e.to_string(),
        DialError::NotReady { stage, view } => {
            tracing::warn!(stage, "desktop connection pending");
            view.reason
        }
    }
}

/// 预连接和当前页面按顺序使用同一个拨号器。只保留握手结果，不预读页面数据。
struct Connection {
    dialer: AppDialer<DesktopParts>,
    prepared: Option<std::result::Result<(Client, Incoming), DialError>>,
}

#[derive(Clone)]
pub struct Desktop {
    client: watch::Sender<Option<Arc<Client>>>,
    connection: Arc<Mutex<Connection>>,
    generation: watch::Sender<u64>,
    uploading: Arc<Mutex<()>>,
}
impl Default for Desktop {
    fn default() -> Self {
        Self {
            client: watch::channel(None).0,
            connection: Arc::new(Mutex::new(Connection {
                dialer: AppDialer::new(DesktopParts::new(env!("CARGO_PKG_VERSION"))),
                prepared: None,
            })),
            generation: watch::channel(0).0,
            uploading: Arc::default(),
        }
    }
}

async fn request(c: &Client, body: pb::request::Body) -> Result<pb::response::Body> {
    let read = matches!(body, pb::request::Body::Query(_));
    let body = match c.request(body).await {
        Ok(response) => response.body,
        Err(iwork_ipc::client::ClientError::Server(error)) => {
            Some(pb::response::Body::Error(error))
        }
        Err(transport) => return Err(fault(transport)),
    };
    match body {
        Some(pb::response::Body::Error(e)) => {
            if read {
                tracing::warn!(code = e.code, "视图查询失败");
            } else {
                tracing::warn!(code = e.code, "命令被拒绝");
            }
            Err(failure(e))
        }
        Some(body) => Ok(body),
        None => Err(fault("后台回包缺少正文")),
    }
}

async fn query(
    c: &Client,
    op: &str,
    id: &str,
    before: u64,
    keyword: &str,
) -> Result<(u64, Vec<u8>)> {
    let mut output = vec![];
    let mut head = None;
    loop {
        let q = pb::AdeQuery {
            operation: op.into(),
            id: id.into(),
            before: before + output.len() as u64,
            keyword: keyword.into(),
            limit: 100,
        };
        let body = pb::request::Body::Query(pb::Query {
            kind: Some(pb::query::Kind::Ade(q)),
        });
        let pb::response::Body::Result(pb::QueryResult {
            seq,
            kind: Some(pb::query_result::Kind::Ade(page)),
        }) = request(c, body).await?
        else {
            return Err(fault("不是任务查询回包"));
        };
        if head.is_some_and(|h| op == "board" && seq != h) {
            return Err(fault("快照在分片期间更新，重新连接"));
        }
        head = Some(seq);
        if page.more && page.data.is_empty() {
            return Err(fault("分片不完整"));
        }
        output.extend_from_slice(&page.data);
        if !page.more {
            return Ok((seq, output));
        }
    }
}

impl Desktop {
    /// 窗口已建立时与网页并行连接。页面先到则由它自行拨号。
    pub async fn prepare(&self) {
        let Ok(mut connection) = self.connection.try_lock() else {
            return;
        };
        if *self.generation.borrow() == 0 && connection.prepared.is_none() {
            connection.prepared = Some(connection.dialer.dial().await);
        }
    }

    fn connected(&self) -> Result<Arc<Client>> {
        self.client
            .borrow()
            .clone()
            .ok_or_else(|| fault("尚未连上后台"))
    }
    pub async fn command(&self, op: &str, args: Value, key: Option<String>) -> Result<Value> {
        let client = self.connected()?;
        let command = pb::Command {
            command_id: key.unwrap_or_else(|| ulid::Ulid::generate().to_string()),
            kind: Some(pb::command::Kind::Ade(pb::AdeCommand {
                operation: op.into(),
                arguments_json: serde_json::to_vec(&args).map_err(fault)?.into(),
            })),
        };
        let pb::response::Body::Accepted(r) =
            request(&client, pb::request::Body::Command(command)).await?
        else {
            return Err(fault("后台未确认受理"));
        };
        Ok(json!({"seq":r.last_seq,"replayed":r.replayed}))
    }
    pub async fn query(&self, op: &str, id: &str, before: u64, keyword: &str) -> Result<Vec<u8>> {
        let client = self.connected()?;
        Ok(query(&client, op, id, before, keyword).await?.1)
    }
    pub async fn upload(&self, name: &str, bytes: Vec<u8>) -> Result<Value> {
        if bytes.len() > LIMIT {
            return Err(fault("单个附件不能超过 20 MB"));
        }
        let _guard = self.uploading.lock().await;
        let client = self.connected()?;
        let id = ulid::Ulid::generate().to_string();
        let chunks = bytes.len().div_ceil(CHUNK).max(1);
        for i in 0..chunks {
            let offset = i * CHUNK;
            let data = bytes[offset..(offset + CHUNK).min(bytes.len())]
                .to_vec()
                .into();
            client
                .send_chunk(pb::Chunk {
                    upload_id: id.clone(),
                    offset: offset as u64,
                    data,
                    last: i + 1 == chunks,
                })
                .await
                .map_err(fault)?;
        }
        let (_, data) = query(&client, "upload", &id, 0, name).await?;
        serde_json::from_slice(&data).map_err(fault)
    }

    pub async fn attach(&self, send: impl Fn(pb::AdeViewPatch) -> bool + Send + Sync + 'static) {
        let mut stop = self.generation.subscribe();
        let mut page = 0;
        self.generation.send_modify(|g| {
            *g = g.wrapping_add(1);
            page = *g;
        });
        // 等前一个页面彻底退出，再发布新连接。排队期间被替换的页面不再拨号。
        let mut connection = self.connection.lock().await;
        let work = async {
            let mut delay = 250;
            loop {
                let opened = match connection.prepared.take() {
                    Some(first) => first,
                    None => connection.dialer.dial().await,
                };
                let result = match opened {
                    Err(e) => {
                        tracing::warn!("连不上后台服务");
                        Err(fault(describe(e)))
                    }
                    Ok((client, incoming)) => {
                        delay = 250;
                        self.listen(client, incoming, &send).await
                    }
                };
                self.client.send_replace(None);
                match result {
                    Ok(()) => return,
                    Err(e) => {
                        let diagnostic = e["message"]
                            .as_str()
                            .unwrap_or("连接中断，正在重新连接")
                            .to_owned();
                        if !send(pb::AdeViewPatch {
                            diagnostic,
                            ..Default::default()
                        }) {
                            return;
                        }
                    }
                }
                tokio::time::sleep(Duration::from_millis(delay)).await;
                delay = (delay * 2).min(5000);
            }
        };
        tokio::select! {
            biased;
            _ = stop.wait_for(|current| *current != page) => {},
            _ = work => {},
        }
        self.client.send_replace(None);
    }

    async fn listen(
        &self,
        client: Client,
        mut incoming: Incoming,
        send: &(impl Fn(pb::AdeViewPatch) -> bool + Sync),
    ) -> Result<()> {
        let (seq, bytes) = query(&client, "board", "", 0, "").await?;
        client
            .subscribe(
                1,
                pb::SubscriptionScope {
                    kind: Some(pb::subscription_scope::Kind::Ade(pb::AdeScope {})),
                },
                seq,
            )
            .await
            .map_err(fault)?;
        self.client.send_replace(Some(Arc::new(client)));
        if !send(pb::AdeViewPatch {
            seq,
            snapshot_json: bytes.into(),
            ..Default::default()
        }) {
            return Ok(());
        }
        let mut frame = pb::AdeViewPatch::default();
        let mut clock = tokio::time::interval(FRAME);
        clock.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _=clock.tick(),if !frame.changes.is_empty()||!frame.deltas.is_empty()||!frame.snapshot_json.is_empty()=>{
                    if !send(std::mem::take(&mut frame)){return Ok(())}
                }
                item=incoming.next()=>match item{
                    Some(IncomingItem::Event(e))=>accept(&mut frame,*e)?,
                    Some(IncomingItem::Subscribed{subscribed,..})=>{
                        if let Some(s)=subscribed.snapshot{
                            for r in s.results{
                                if let Some(pb::query_result::Kind::Ade(ade))=r.kind{
                                    frame=pb::AdeViewPatch{seq:r.seq,snapshot_json:ade.data,..Default::default()}
                                }
                            }
                        }
                    }
                    Some(IncomingItem::ServerError(e))=>return Err(failure(e)),
                    Some(IncomingItem::ViewResult{..})=>return Err(fault("后台返回了不支持的视图")),
                    Some(IncomingItem::Closed(_))|None=>return Err(fault("与后台的连接已断开，正在重新连接")),
                }
            }
        }
    }
}
fn accept(frame: &mut pb::AdeViewPatch, event: pb::Event) -> Result<()> {
    match event.body {
        Some(pb::event::Body::Persisted(e)) => {
            frame.seq = e.seq;
            if let Some(pb::domain_event::Event::AdeChanged(row)) = e.event.and_then(|d| d.event) {
                if row.collection == "records" {
                    frame.deltas.retain(|d| d.message_id != row.id);
                }
                frame.changes.push(row);
            }
        }
        Some(pb::event::Body::Transient(e)) => match e.event {
            Some(pb::transient_event::Event::AdeDelta(d)) => {
                if !d.message_id.is_empty()
                    && let Some(old) = frame
                        .deltas
                        .iter_mut()
                        .find(|r| r.task == d.task && r.message_id == d.message_id)
                {
                    old.text.push_str(&d.text)
                } else {
                    frame.deltas.push(d)
                }
            }
            Some(pb::transient_event::Event::SubscriptionLagging(_)) => {
                return Err(fault("正在同步后台事件"));
            }
            _ => {}
        },
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn t13_stream_is_coalesced_without_duplicating_committed_text() {
        let mut frame = pb::AdeViewPatch::default();
        for text in ["一", "二", "三"] {
            let d = pb::AdeDelta {
                task: "a".into(),
                message_id: "m".into(),
                role: "agent".into(),
                text: text.into(),
            };
            let e = pb::TransientEvent {
                event: Some(pb::transient_event::Event::AdeDelta(d)),
            };
            accept(
                &mut frame,
                pb::Event {
                    body: Some(pb::event::Body::Transient(e)),
                    ..Default::default()
                },
            )
            .unwrap();
        }
        assert_eq!(frame.deltas.len(), 1);
        assert_eq!(frame.deltas[0].text, "一二三");
        let change = pb::AdeChanged {
            collection: "records".into(),
            id: "m".into(),
            ..Default::default()
        };
        let event = pb::DomainEvent {
            event: Some(pb::domain_event::Event::AdeChanged(change)),
        };
        let body = pb::PersistedEvent {
            seq: 7,
            event: Some(event),
            ..Default::default()
        };
        accept(
            &mut frame,
            pb::Event {
                body: Some(pb::event::Body::Persisted(body)),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(frame.deltas.is_empty());
        assert_eq!(frame.changes.len(), 1);
        assert_eq!(frame.seq, 7)
    }
}
