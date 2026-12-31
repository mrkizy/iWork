//! 只在显式开启调试级别时记录线上请求的结构。参数、标识符、正文和返回值不进入日志。
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
const TARGET: &str = "iwork_agent_acp::contract";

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
