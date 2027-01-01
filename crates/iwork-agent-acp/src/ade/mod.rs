//! 同一个 ACP 客户端负责两家适配器。所有厂商标识、模式和 CLI 差异留在这里。
mod activity;
mod catalog;
mod contract;
#[cfg(all(test, unix))]
mod images_test;
mod mcp;
mod plans;
mod provider;
mod quota;
mod updates;
mod wake;
mod wire;
#[cfg(all(test, unix))]
mod wire_fixture;

use crate::process::{GRACE_PERIOD, SupervisedProcess};
use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v2::{InitializeOutcome, schema::*};
use base64::{Engine, engine::general_purpose::STANDARD};
use iwork_domain::ade::{Code, Fault, Provider, Result};
use iwork_ports::ade::{AgentPort, Channel, SessionRequest, Signal};
pub use provider::{Adapters, VENDORS};
use provider::{Vendor, vendor};
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::time::{Instant, timeout, timeout_at};
use wire::Wire;

const FRAME_LIMIT: usize = 8 * 1024 * 1024;
const OPEN_TIMEOUT: Duration = Duration::from_secs(90);

impl AgentPort for Adapters {
    async fn providers(&self) -> Vec<Provider> {
        let (a, b) = tokio::join!(self.detect(VENDORS[0]), self.detect(VENDORS[1]));
        vec![a, b]
    }
    async fn run(&self, mut req: SessionRequest, channel: impl Channel) -> Result<()> {
        let channel = Arc::new(channel);
        while let Some(next) = self.session(req, channel.clone()).await? {
            req = next;
        }
        Ok(())
    }
}

impl Adapters {
    // 只有尚未发给当前进程、需要新连接的请求才可以返回给外层。
    async fn session<C: Channel>(
        &self,
        mut req: SessionRequest,
        channel: Arc<C>,
    ) -> Result<Option<SessionRequest>> {
        let vendor = vendor(&req.vendor)?;
        let collision = self.check_collision(vendor, &req.cwd).await?;
        let launch = self.launch(vendor)?;
        let (process, pipes) = SupervisedProcess::spawn(&launch)
            .map_err(|e| Fault::unavailable(format!("启动适配器失败，{e}")))?;
        let wire = wire::connect(pipes, channel.clone(), req.tools.clone()).await?;
        if let Some(waited) = collision {
            wake::record(wire.connection, "collision", waited.as_micros() as u64);
        }
        let mut failure = wire.updates.problem.subscribe();
        let work = async {
            let mut deadline = Instant::now() + OPEN_TIMEOUT;
            let (id, accepts_images) = tokio::select! {
                opened = timeout_at(deadline, open(&wire, vendor, &req)) =>
                    opened.map_err(|_| Fault::unavailable("建立厂商会话超时"))??,
                _ = channel.cancelled() => return Err(Fault::new(Code::Cancelled,"建立会话已取消")),
            };
            loop {
                let setup = configure(&wire, vendor, &req, channel.as_ref(), &id, accepts_images);
                tokio::select! {
                    result = timeout_at(deadline, setup) =>
                        result.map_err(|_| Fault::unavailable("确认厂商会话选项超时"))??,
                    _ = channel.cancelled() => return Err(Fault::new(Code::Cancelled,"配置会话已取消")),
                }
                if req.input.is_empty() && req.images.is_empty() {
                    if req.tools.is_empty() && req.session.is_empty() {
                        quota::read(&wire, channel.as_ref()).await?;
                    }
                    return Ok(None);
                }
                let content = prompt_content(&mut req, accepts_images)?;
                run_prompt(&wire, &id, content, vendor, channel.as_ref(), &process).await?;
                let next = tokio::select! {
                    result = channel.next_turn() => result?,
                    _ = channel.cancelled() => None,
                };
                let Some(next) = next else {
                    return Ok(None);
                };
                if !compatible(&req, &next, id.0.as_ref()) {
                    return Ok(Some(next));
                }
                req = next;
                deadline = Instant::now() + OPEN_TIMEOUT;
            }
        };
        let result = tokio::select! {
            r=work=>r,
            e=process.exited()=>Err(Fault::unavailable(format!("适配器意外退出，{}",e.description))),
            fault=failure.wait_for(|e|e.is_some())=>Err(fault.ok().and_then(|e|e.clone()).unwrap_or_else(||Fault::unavailable("ACP 更新通道关闭"))),
        };
        drop(wire);
        if process
            .wait_exit(Duration::from_millis(300))
            .await
            .is_none()
        {
            process.shutdown().await
        }
        if !process.kill_tree_and_wait().await {
            return Err(Fault::internal("未能确认厂商进程树已结束"));
        }
        result
    }
}

fn compatible(current: &SessionRequest, next: &SessionRequest, session: &str) -> bool {
    !session.is_empty()
        && next.session == session
        && current.vendor == next.vendor
        && current.cwd == next.cwd
        && current.model == next.model
        && current.effort == next.effort
        && current.prompt == next.prompt
        && current.tools == next.tools
}

async fn run_prompt(
    wire: &Wire,
    id: &SessionId,
    content: Vec<ContentBlock>,
    vendor: Vendor,
    channel: &impl Channel,
    process: &SupervisedProcess,
) -> Result<()> {
    let run = prompt(wire, id, content, vendor, channel);
    tokio::pin!(run);
    tokio::select! {
        biased;
        r=&mut run=>r,
        _=channel.cancelled()=>{
            wire.updates.cancelling.store(true, Ordering::Release);
            process.record().await;
            if wire.cx.send_notification(CancelSessionNotification::new(id.clone())).is_err(){
                tracing::warn!("adapter closed before cancellation");
            }
            let _=timeout(GRACE_PERIOD,&mut run).await;
            Err(Fault::new(Code::Cancelled,"任务已取消"))
        }
    }
}

fn protocol(method: &'static str) -> impl Fn(agent_client_protocol::Error) -> Fault {
    move |err| {
        let description = err.to_string().to_lowercase();
        let why = if description.contains("auth") || description.contains("login") {
            "需要通过厂商 CLI 登录"
        } else if description.contains("quota") || description.contains("rate limit") {
            "额度不足或受到限流"
        } else if description.contains("model") {
            "模型不可用"
        } else if description.contains("not found") {
            "厂商找不到会话"
        } else {
            "厂商拒绝请求或连接中断"
        };
        Fault::unavailable(format!("ACP {method} 失败，{why}"))
    }
}

async fn open(wire: &Wire, v: Vendor, req: &SessionRequest) -> Result<(SessionId, bool)> {
    let cx = &wire.cx;
    let caps = ClientCapabilities::new()
        .elicitation(ElicitationCapabilities::new().form(ElicitationFormCapabilities::new()));
    let handshake = InitializeRequest::new(
        ProtocolVersion::V2,
        Implementation::new("iwork", env!("CARGO_PKG_VERSION")),
    )
    .capabilities(caps);
    let InitializeOutcome::Initialized(init) = cx
        .send_initialize(handshake)
        .block_task()
        .await
        .map_err(protocol("initialize"))?
    else {
        return Err(Fault::unavailable("适配器不支持 ACP v2，会话尚未启动"));
    };
    if init.info.version != v.version {
        return Err(Fault::unavailable(format!(
            "需要 {} {}",
            v.adapter, v.version
        )));
    }
    let caps = init
        .capabilities
        .session
        .ok_or_else(|| Fault::unavailable("适配器缺少会话能力"))?;
    if caps.system_prompt.is_none() && !req.prompt.is_empty() {
        return Err(Fault::unavailable("适配器不支持追加提示词"));
    }
    let prompt = (!req.prompt.is_empty()).then(|| {
        SystemPrompt::new(vec![ContentBlock::Text(TextContent::new(
            req.prompt.clone(),
        ))])
        .mode(SystemPromptMode::Append)
    });
    let servers = if req.tools.is_empty() {
        vec![]
    } else {
        if caps.mcp.as_ref().and_then(|m| m.acp.as_ref()).is_none() {
            return Err(Fault::unavailable(
                "适配器不支持当前版本的协作工具，请升级 CLI",
            ));
        }
        vec![McpServer::Acp(McpServerAcp::new(mcp::SERVER, mcp::SERVER))]
    };
    let id = if req.session.is_empty() {
        let new = NewSessionRequest::new(req.cwd.clone())
            .mcp_servers(servers)
            .system_prompt(prompt);
        let response = cx
            .send_request(new)
            .block_task()
            .await
            .map_err(protocol("session/new"))?;
        response.session_id
    } else {
        let id = SessionId::new(req.session.clone());
        let load = ResumeSessionRequest::new(id.clone(), req.cwd.clone())
            .mcp_servers(servers)
            .system_prompt(prompt);
        cx.send_request(load)
            .block_task()
            .await
            .map_err(protocol("session/resume"))?;
        id
    };
    let images = caps
        .prompt
        .as_ref()
        .and_then(|p| p.image.as_ref())
        .is_some();
    Ok((id, images))
}

async fn configure(
    wire: &Wire,
    v: Vendor,
    req: &SessionRequest,
    channel: &impl Channel,
    id: &SessionId,
    images: bool,
) -> Result<()> {
    // 第一项必为权限模式，以最后一次写入后返回的实际配置为准。
    let mut current = serde_json::Value::Null;
    for (key, value) in config(v, req) {
        let option = SetSessionConfigOptionRequest::new(
            id.clone(),
            key,
            SessionConfigOptionValue::id(value.to_owned()),
        );
        let answer = wire
            .cx
            .send_request(option)
            .block_task()
            .await
            .map_err(protocol("session/set_config_option"))?;
        current = json!(answer.config_options);
        if catalog::selection(&current, key) != Some(value) {
            return Err(Fault::unavailable(format!("厂商没有接受 {key} 选择")));
        }
    }
    verify_config(v, req, &current)?;
    wire.updates.opened(&current, v)?;
    contract::verified(wire.connection);
    if !req.tools.is_empty() {
        timeout(Duration::from_secs(15), async {
            while !wire.updates.ready.load(Ordering::Acquire) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .map_err(|_| Fault::unavailable("iwork 协作工具未加载，请检查同名 MCP 或 CLI 版本"))?;
    }
    channel
        .signal(Signal::Started {
            session: id.0.to_string(),
            model: catalog::selection(&current, "model")
                .unwrap_or_default()
                .into(),
            models: catalog::models(&current).unwrap_or_default(),
            efforts: catalog::choices(&current, v.effort),
            images,
        })
        .await?;
    Ok(())
}

/// 设置模式没有可选分支。仅在任务显式指定时才设置其他值。
fn config(v: Vendor, req: &SessionRequest) -> impl Iterator<Item = (&'static str, &str)> {
    [
        ("mode", v.mode),
        ("model", req.model.as_str()),
        (v.effort, req.effort.as_str()),
    ]
    .into_iter()
    .filter(|(_, value)| !value.is_empty())
}

fn verify_config(v: Vendor, req: &SessionRequest, current: &serde_json::Value) -> Result<()> {
    for (key, expected) in config(v, req) {
        if catalog::selection(current, key) != Some(expected) {
            return Err(Fault::unavailable(format!("厂商未保留 {key} 选择")));
        }
    }
    Ok(())
}

fn prompt_content(request: &mut SessionRequest, accepts_images: bool) -> Result<Vec<ContentBlock>> {
    if !accepts_images && !request.images.is_empty() && request.input.trim().is_empty() {
        return Err(Fault::invalid("当前厂商不接受图片，且缺少文件路径"));
    }
    let mut content = vec![ContentBlock::Text(TextContent::new(std::mem::take(
        &mut request.input,
    )))];
    let images = std::mem::take(&mut request.images);
    if accepts_images {
        for (mime, data) in images {
            content.push(ContentBlock::Image(ImageContent::new(
                STANDARD.encode(data),
                mime,
            )))
        }
    }
    Ok(content)
}

// 只保留原文字，避免对大图做第二份编码。调用方已经校验并在原文列出每一份附件的路径。
fn path_alternative(vendor: Vendor, content: &[ContentBlock]) -> Option<ContentBlock> {
    let [text @ ContentBlock::Text(body), images @ ..] = content else {
        return None;
    };
    (vendor.id == "codex"
        && !body.text.trim().is_empty()
        && !images.is_empty()
        && images.iter().all(|p| matches!(p, ContentBlock::Image(_))))
    .then(|| text.clone())
}

// 仅原版适配器在插入消息前的这一种拒绝可确认尚未开始回合，见 ADR 0074。
fn rejected_image(err: &agent_client_protocol::Error) -> bool {
    err.code.value() == -32600
        && err.message == "Invalid request"
        && err.data.as_ref().and_then(|v| v.as_str())
            == Some("The current model does not support image input")
}

async fn prompt(
    wire: &Wire,
    id: &SessionId,
    mut content: Vec<ContentBlock>,
    vendor: Vendor,
    channel: &impl Channel,
) -> Result<()> {
    if wire.updates.live.load(Ordering::Acquire) {
        wire.updates.resume()?;
    } else {
        wire.updates.begin(id.0.as_ref());
    }
    let mut alternative = path_alternative(vendor, &content);
    loop {
        let turn = PromptRequest::new(id.clone(), content);
        if let Err(err) = wire.cx.send_request(turn).block_task().await {
            if rejected_image(&err)
                && let Some(text) = alternative.take()
                && !wire.updates.cancelling.load(Ordering::Acquire)
            {
                channel.signal(Signal::ImagesByPath).await?;
                content = vec![text];
                continue;
            }
            return Err(protocol("session/prompt")(err));
        }
        // 此次已收到插入回执。用户问题等后续通知失败时不得再用原输入。
        alternative = None;
        // v2 的回执只确认消息已受理，执行结果另由 state_update 发布。
        let Some(notice) = wire.updates.drain().await? else {
            return Ok(());
        };
        content = vec![ContentBlock::Text(TextContent::new(notice))];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v2_v4_r4_only_reuse_the_same_session_and_execution_settings() {
        let before = SessionRequest {
            vendor: "engine".into(),
            cwd: "/a".into(),
            prompt: "guide".into(),
            tools: vec![json!({"name":"tools"})],
            ..Default::default()
        };
        let next = SessionRequest {
            session: "session".into(),
            input: "answer".into(),
            images: vec![("image/png".into(), vec![1])],
            ..before.clone()
        };
        assert!(compatible(&before, &next, "session"));
        assert!(!compatible(&before, &before, ""));
        for changed in [
            SessionRequest {
                session: "other".into(),
                ..next.clone()
            },
            SessionRequest {
                vendor: "other".into(),
                ..next.clone()
            },
            SessionRequest {
                cwd: "/b".into(),
                ..next.clone()
            },
            SessionRequest {
                model: "changed".into(),
                ..next.clone()
            },
            SessionRequest {
                effort: "changed".into(),
                ..next.clone()
            },
            SessionRequest {
                prompt: "different".into(),
                ..next.clone()
            },
            SessionRequest {
                tools: vec![],
                ..next.clone()
            },
        ] {
            assert!(!compatible(&before, &changed, "session"));
        }
    }

    #[test]
    fn ac33_a2_image_blocks_are_supplemental_to_the_path() {
        let request = || SessionRequest {
            input: "原文\n附件「图.png」（image/png）：/data/attachments/image".into(),
            images: vec![("image/png".into(), vec![0, 1, 2])],
            ..Default::default()
        };
        for supported in [true, false] {
            let parts = prompt_content(&mut request(), supported).unwrap();
            let content = serde_json::to_value(&parts).unwrap();
            assert_eq!(content[0]["text"], request().input);
            if supported {
                assert_eq!(parts.len(), 2);
                assert_eq!(content[1]["data"], "AAEC");
            } else {
                assert_eq!(parts.len(), 1);
            }
        }
        let mut missing = request();
        missing.input.clear();
        assert!(prompt_content(&mut missing, false).is_err());
    }

    #[test]
    fn r5_r7_only_set_the_mode_by_default_and_pass_explicit_choices() {
        for v in VENDORS {
            let mut request = SessionRequest::default();
            assert_eq!(config(v, &request).collect::<Vec<_>>(), [("mode", v.mode)]);
            request.model = "chosen".into();
            assert_eq!(
                config(v, &request).collect::<Vec<_>>(),
                [("mode", v.mode), ("model", "chosen")]
            );
            request.effort = "high".into();
            assert_eq!(
                config(v, &request).collect::<Vec<_>>(),
                [("mode", v.mode), ("model", "chosen"), (v.effort, "high")]
            );
        }
    }

    #[test]
    fn r5_r7_a_later_config_may_not_undo_an_earlier_selection() {
        let v = VENDORS[0];
        let req = SessionRequest {
            model: "m".into(),
            effort: "high".into(),
            ..Default::default()
        };
        let mut result = json!([{"configId":"mode","currentValue":v.mode},{"configId":"model","currentValue":"m"},{"configId":v.effort,"currentValue":"high"}]);
        assert!(verify_config(v, &req, &result).is_ok());
        result[0]["currentValue"] = json!("default");
        assert!(verify_config(v, &req, &result).is_err());
        result[0]["currentValue"] = json!(v.mode);
        result[1]["currentValue"] = json!("other");
        assert!(verify_config(v, &req, &result).is_err());
    }
}
