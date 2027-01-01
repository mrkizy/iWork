//! 只在显式开启调试级别时记录线上请求的结构。参数、标识符、正文和返回值不进入日志。
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;
const TARGET: &str = "iwork_agent_acp::contract";
const TIMING: &str = "iwork_agent_acp::latency";
const LIFECYCLE: &str = "iwork_agent_acp::lifecycle";

pub(super) fn timing_enabled() -> bool {
    tracing::enabled!(target: TIMING, tracing::Level::DEBUG)
        || tracing::enabled!(target: LIFECYCLE, tracing::Level::DEBUG)
}

// 不保留原始状态、原生会话号、命令或错误。未报告后台工作与明确报告空列表含义不同。
#[derive(Debug, PartialEq, Eq)]
struct Phase {
    root: bool,
    state: &'static str,
    stop: &'static str,
    reported: bool,
    terminals: usize,
    children: usize,
    other: usize,
}

fn phase(state: &super::updates::Updates, method: &str, params: &Value) -> Option<Phase> {
    let update = &params["update"];
    if method != "session/update"
        || update["sessionUpdate"] != "state_update"
        || !state.live.load(Ordering::Acquire)
    {
        return None;
    }
    let mut sample = Phase {
        root: state.live_root(params),
        state: match update["state"].as_str() {
            Some("running") => "running",
            Some("idle") => "idle",
            Some("requires_action") => "requires_action",
            _ => "unknown",
        },
        stop: match update["stopReason"].as_str() {
            Some("end_turn") => "end_turn",
            Some("cancelled") => "cancelled",
            Some("error") => "error",
            Some("refusal") => "refusal",
            Some("max_tokens" | "max_turn_requests") => "limit",
            _ if update["stopReason"].is_null() => "none",
            _ => "unknown",
        },
        reported: false,
        terminals: 0,
        children: 0,
        other: 0,
    };
    if let Some(list) = update["background"].as_array() {
        sample.reported = true;
        for item in list {
            match item["type"].as_str() {
                Some("terminal") => sample.terminals += 1,
                Some("subagent") => sample.children += 1,
                _ => sample.other += 1,
            }
        }
    }
    Some(sample)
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
    let Ok(duration) = at.duration_since(SystemTime::UNIX_EPOCH) else {
        return;
    };
    let received_us = duration.as_micros() as u64;
    if tracing::enabled!(target: TIMING, tracing::Level::DEBUG)
        && let Some(bytes) = public_chunk_size(state, method, params)
    {
        tracing::debug!(target: TIMING, connection, received_us, bytes, "agent text frame");
    }
    if tracing::enabled!(target: LIFECYCLE, tracing::Level::DEBUG)
        && let Some(p) = phase(state, method, params)
    {
        tracing::debug!(target: LIFECYCLE, connection, received_us, root=p.root, state=p.state,
            stop=p.stop, reported=p.reported, terminals=p.terminals, children=p.children,
            other=p.other, "ACP execution state");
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
    Quota,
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
        "quota/status" => Some(Request::Quota),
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
    fn r6_state_trace_omits_replay_identifiers_and_unrecognised_payloads() {
        let u = super::super::updates::Updates::default();
        let mut p = json!({"sessionId":"private-child","update":{"sessionUpdate":"state_update",
            "state":"private-state","stopReason":"private-error","error":{"message":"private"},
            "background":[{"type":"terminal","terminalId":"private"},{"type":"subagent","sessionId":"private"},
                          {"type":"private","command":"private"}]}});
        assert_eq!(phase(&u, "session/update", &p), None);
        u.begin("private-main");
        let sample = phase(&u, "session/update", &p).unwrap();
        assert!(!format!("{sample:?}").contains("private"));
        assert_eq!(
            sample,
            Phase {
                root: false,
                state: "unknown",
                stop: "unknown",
                reported: true,
                terminals: 1,
                children: 1,
                other: 1
            }
        );
        p = json!({"sessionId":"private-main","update":{"sessionUpdate":"state_update","state":"idle"}});
        let sample = phase(&u, "session/update", &p).unwrap();
        assert!(sample.root && !sample.reported);
        assert_eq!((sample.state, sample.stop), ("idle", "none"));
        p["update"]["background"] = json!([]);
        p["update"]["stopReason"] = json!("end_turn");
        let sample = phase(&u, "session/update", &p).unwrap();
        assert!(sample.reported);
        assert_eq!(sample.stop, "end_turn");
        assert_eq!(phase(&u, "other", &p), None);
        p["update"]["sessionUpdate"] = json!("agent_thought_chunk");
        assert_eq!(phase(&u, "session/update", &p), None);
    }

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
