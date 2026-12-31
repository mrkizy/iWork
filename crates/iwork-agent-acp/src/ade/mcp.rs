//! ACP 的连接就是调用身份，不开单独的工具端口。
use agent_client_protocol::v2::schema::*;
use iwork_ports::ade::{Channel, Signal};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};

pub const SERVER: &str = "iwork";

pub fn allow(options: &[PermissionOption]) -> RequestPermissionResponse {
    let outcome = [
        PermissionOptionKind::AllowOnce,
        PermissionOptionKind::AllowAlways,
    ]
    .iter()
    .find_map(|kind| options.iter().find(|o| o.kind == *kind))
    .map(|o| {
        RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(o.option_id.clone()))
    })
    .unwrap_or_else(|| RequestPermissionOutcome::Cancelled(CancelledPermissionOutcome::new()));
    RequestPermissionResponse::new(outcome)
}

pub async fn serve<C: Channel>(
    request: MessageMcpRequest,
    channel: &C,
    tools: &[Value],
    ready: &AtomicBool,
) -> MessageMcpResponse {
    if request.server_id.0.as_ref() != SERVER {
        return MessageMcpResponse::error(McpError::new(-32602, "未知 MCP 服务"));
    }
    let params = Value::Object(request.params.unwrap_or_default());
    let mut body = match request.method.as_str() {
        "server/discover" => {
            json!({"supportedVersions":["2026-07-28"],"capabilities":{"tools":{}},"serverInfo":{"name":SERVER,"version":env!("CARGO_PKG_VERSION")}})
        }
        "tools/list" => {
            ready.store(true, Ordering::Release);
            json!({"tools":tools})
        }
        "tools/call" => {
            let tool = params["name"].as_str().unwrap_or_default();
            if !tools.iter().any(|t| t["name"] == tool) {
                return MessageMcpResponse::error(McpError::new(-32602, "此会话没有该工具"));
            }
            let call = Signal::Invoke {
                request: request.request_id.0.to_string(),
                tool: tool.into(),
                args: params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({})),
            };
            let (is_error, text) = match channel.signal(call).await {
                Ok(value) => (false, value.to_string()),
                Err(fault) => (true, json!(fault).to_string()),
            };
            json!({"content":[{"type":"text","text":text}],"isError":is_error})
        }
        "ping" => json!({}),
        _ => return MessageMcpResponse::error(McpError::new(-32601, "未实现的 MCP 方法")),
    };
    body["resultType"] = json!("complete");
    body["cacheScope"] = json!("private");
    body["ttlMs"] = json!(0);
    MessageMcpResponse::success(body)
}

#[test]
fn r5_select_once_without_changing_future_permissions() {
    let choices: Vec<PermissionOption> = serde_json::from_value(json!([
        {"kind":"allow_always","optionId":"all","name":"always"},
        {"kind":"reject_once","optionId":"no","name":"reject"},
        {"kind":"allow_once","optionId":"yes","name":"allow"}
    ]))
    .unwrap();
    assert_eq!(json!(allow(&choices))["outcome"]["optionId"], "yes");
    assert_eq!(json!(allow(&choices[..1]))["outcome"]["optionId"], "all");
    assert_eq!(
        json!(allow(&choices[1..2]))["outcome"]["outcome"],
        "cancelled"
    );
}
