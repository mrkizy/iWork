//! 只在显式开启调试级别时记录线上请求的结构。参数、标识符、正文和返回值不进入日志。
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;
const TARGET: &str = "iwork_agent_acp::contract";
const TIMING: &str = "iwork_agent_acp::latency";

pub(super) fn timing_enabled() -> bool {
    tracing::enabled!(target: TIMING, tracing::Level::DEBUG)
}

fn public_chunk_size(
    state: &super::updates::Updates,
    method: &str,
    params: &Value,
) -> Option<usize> {
    let update = &params["update"];
    if method == "session/update"
        && update["sessionUpdate"] == "agent_message_chunk"
        && state.live_root(params)
    {
        let text = update["content"]["text"].as_str()?;
        return (!text.is_empty()).then_some(text.len());
    }
    None
}

pub(super) fn received(
    connection: u64,
    at: SystemTime,
    state: &super::updates::Updates,
    method: &str,
    params: &Value,
) {
    if let Some(bytes) = public_chunk_size(state, method, params)
        && let Ok(duration) = at.duration_since(SystemTime::UNIX_EPOCH)
    {
        let received_us = duration.as_micros() as u64;
        tracing::debug!(target: TIMING, connection, received_us, bytes, "agent text frame");
    }
}

pub(super) fn next() -> u64 {
    static COUNT: AtomicU64 = AtomicU64::new(1);
    COUNT.fetch_add(1, Ordering::Relaxed)
}

#[derive(Debug, PartialEq, Eq)]
enum Request {
    Open {
        resume: bool,
        append: bool,
        chars: usize,
        only_iwork: bool,
    },
    FullAccess,
    Model,
    Effort,
    OtherOption,
    Prompt,
    Cancel,
}

fn shape(message: &Value) -> Option<Request> {
    let p = &message["params"];
    match message["method"].as_str()? {
        method @ ("session/new" | "session/resume") => {
            let prompt = &p["systemPrompt"];
            let chars = prompt["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| c["text"].as_str())
                .map(|s| s.chars().count())
                .sum();
            let only_iwork=p["mcpServers"].as_array().is_some_and(|servers| matches!(servers.as_slice(), [s] if s["name"] == super::mcp::SERVER && s["type"] == "acp"));
            Some(Request::Open {
                resume: method == "session/resume",
                append: prompt["mode"] == "append",
                chars,
                only_iwork,
            })
        }
        "session/set_config_option" => Some(match p["configId"].as_str()? {
            "mode" if super::VENDORS.iter().any(|v| p["value"] == v.mode) => Request::FullAccess,
            "model" => Request::Model,
            tag if super::VENDORS.iter().any(|v| v.effort == tag) => Request::Effort,
            _ => Request::OtherOption,
        }),
        "session/prompt" => Some(Request::Prompt),
        "session/cancel" => Some(Request::Cancel),
        _ => None,
    }
}

pub(super) fn sent(connection: u64, line: &str) {
    if tracing::enabled!(target: TARGET, tracing::Level::DEBUG)
        && let Ok(value) = serde_json::from_str::<Value>(line)
        && let Some(request) = shape(&value)
    {
        tracing::debug!(target: TARGET, connection, ?request,"ACP request");
    }
}

pub(super) fn verified(connection: u64) {
    tracing::debug!(target: TARGET, connection, "ACP options confirmed");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t13_timing_counts_only_live_root_text_bytes() {
        let state = super::super::updates::Updates::default();
        let mut data = serde_json::json!({
            "sessionId":"main", "update":{"sessionUpdate":"agent_message_chunk",
            "content":{"text":"甲乙😀","metadata":"sensitive"}}
        });
        let count = |params: &Value| public_chunk_size(&state, "session/update", params);
        assert_eq!(count(&data), None);
        state.begin("main");
        assert_eq!(count(&data), Some(10));
        assert_eq!(public_chunk_size(&state, "other", &data), None);
        data["sessionId"] = "child".into();
        assert_eq!(count(&data), None);
        data["sessionId"] = "main".into();
        for kind in ["tool_call", "agent_thought_chunk", "plan_update"] {
            data["update"]["sessionUpdate"] = kind.into();
            assert_eq!(count(&data), None);
        }
        data["update"]["sessionUpdate"] = "agent_message_chunk".into();
        data["update"]["content"]["text"] = "".into();
        assert_eq!(count(&data), None);
    }
    use serde_json::json;
    #[test]
    fn r2_r5_r7_contract_trace_is_structural() {
        let input = json!({"method":"session/resume","params":{"cwd":"private","sessionId":"secret",
          "systemPrompt":{"mode":"append","content":[{"type":"text","text":"你好🙂"}]},
          "mcpServers":[{"type":"acp","name":"iwork","serverId":"iwork"}]}});
        assert_eq!(
            shape(&input),
            Some(Request::Open {
                resume: true,
                append: true,
                chars: 3,
                only_iwork: true
            })
        );
        let input = json!({"method":"session/set_config_option","params":{"configId":"model","value":"private"}});
        assert_eq!(shape(&input), Some(Request::Model));
        let unknown = json!({"method":"private","id":"private"});
        assert_eq!(shape(&unknown), None);
        for v in super::super::VENDORS {
            let input = json!({"method":"session/set_config_option","params":{"configId":"mode","value":v.mode}});
            assert_eq!(shape(&input), Some(Request::FullAccess));
        }
    }
}
