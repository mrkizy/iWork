//! 同一个 ACP 客户端负责两家适配器。所有厂商标识、模式和 CLI 差异留在这里。
mod mcp;
mod provider;
mod updates;
mod wire;

use crate::process::{GRACE_PERIOD, SupervisedProcess};
use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::schema::{self as acp, *};
use base64::{Engine, engine::general_purpose::STANDARD};
use iwork_domain::ade::{Code, Fault, Provider, Result, Usage};
use iwork_ports::ade::{AgentPort, Channel, SessionRequest, Signal};
pub use provider::{Adapters, VENDORS};
use provider::{Vendor, vendor};
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::time::timeout;
use wire::Wire;

const FRAME_LIMIT: usize = 8 * 1024 * 1024;

impl AgentPort for Adapters {
    async fn providers(&self) -> Vec<Provider> {
        let (a, b) = tokio::join!(self.detect(VENDORS[0]), self.detect(VENDORS[1]));
        vec![a, b]
    }
    async fn run(&self, req: SessionRequest, channel: impl Channel) -> Result<()> {
        let vendor = vendor(&req.vendor)?;
        self.check_collision(vendor, &req.cwd).await?;
        let launch = self.launch(vendor)?;
        let (process, pipes) = SupervisedProcess::spawn(&launch)
            .map_err(|e| Fault::unavailable(format!("启动适配器失败，{e}")))?;
        let channel = Arc::new(channel);
        let wire = wire::connect(pipes, channel.clone(), req.tools.clone()).await?;
        let mut failure = wire.updates.problem.subscribe();
        let work = async {
            let id = timeout(
                Duration::from_secs(90),
                open(&wire, vendor, &req, channel.as_ref()),
            )
            .await
            .map_err(|_| Fault::unavailable("建立厂商会话超时"))??;
            if req.input.is_empty() && req.images.is_empty() {
                return Ok(());
            }
            let run = prompt(&wire, &id, req, channel.as_ref());
            tokio::pin!(run);
            tokio::select! {
                r=&mut run=>r,
                _=channel.cancelled()=>{
                    process.record().await;
                    if wire.cx.send_notification(CancelNotification::new(id.clone())).is_err(){
                        tracing::warn!("adapter closed before cancellation");
                    }
                    let _=timeout(GRACE_PERIOD,&mut run).await;
                    Err(Fault::new(Code::Cancelled,"任务已取消"))
                }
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

async fn open<C: Channel>(
    wire: &Wire,
    v: Vendor,
    req: &SessionRequest,
    channel: &C,
) -> Result<SessionId> {
    let cx = &wire.cx;
    let meta = serde_json::from_value::<acp::Meta>(
        json!({"jetbrains":{"air":{"version":1,"capabilities":["asyncTasks","nativeSubagentSessions"]}}}),
    )?;
    let caps = ClientCapabilities::new()
        .elicitation(ElicitationCapabilities::new().form(ElicitationFormCapabilities::new()))
        .meta(meta);
    let handshake = InitializeRequest::new(ProtocolVersion::V1)
        .client_capabilities(caps)
        .client_info(Implementation::new("iwork", env!("CARGO_PKG_VERSION")));
    let init = cx
        .send_request(handshake)
        .block_task()
        .await
        .map_err(protocol("initialize"))?;
    if init
        .agent_info
        .as_ref()
        .is_none_or(|i| i.version != v.version)
    {
        return Err(Fault::unavailable(format!(
            "需要 {} {}",
            v.adapter, v.version
        )));
    }
    let caps = init.agent_capabilities;
    if caps.session_capabilities.system_prompt.is_none() && !req.prompt.is_empty() {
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
        if !caps.mcp_capabilities.acp {
            return Err(Fault::unavailable(
                "适配器不支持当前版本的协作工具，请升级 CLI",
            ));
        }
        vec![McpServer::Acp(McpServerAcp::new(mcp::SERVER, mcp::SERVER))]
    };
    let (id, modes, options) = if req.session.is_empty() {
        let new = NewSessionRequest::new(req.cwd.clone())
            .mcp_servers(servers)
            .system_prompt(prompt);
        let response = cx
            .send_request(new)
            .block_task()
            .await
            .map_err(protocol("session/new"))?;
        (response.session_id, response.modes, response.config_options)
    } else {
        if !caps.load_session {
            return Err(Fault::unavailable("适配器不支持会话续接"));
        }
        let id = SessionId::new(req.session.clone());
        let load = LoadSessionRequest::new(id.clone(), req.cwd.clone())
            .mcp_servers(servers)
            .system_prompt(prompt);
        let response = cx
            .send_request(load)
            .block_task()
            .await
            .map_err(protocol("session/load"))?;
        (id, response.modes, response.config_options)
    };
    let modes = modes
        .filter(|m| {
            m.available_modes
                .iter()
                .any(|mode| mode.id.0.as_ref() == v.mode)
        })
        .ok_or_else(|| Fault::unavailable("厂商未提供完全权限，请检查管理员策略"))?;
    let mut current = json!(options);
    wire.updates
        .mode
        .send_replace(modes.current_mode_id.0.to_string());
    cx.send_request(SetSessionModeRequest::new(id.clone(), v.mode))
        .block_task()
        .await
        .map_err(protocol("session/set_mode"))?;
    let mut mode = wire.updates.mode.subscribe();
    timeout(Duration::from_secs(5), mode.wait_for(|m| m == v.mode))
        .await
        .map_err(|_| Fault::unavailable("厂商未确认完全权限，已停止发送消息"))?
        .map_err(|_| Fault::unavailable("权限模式确认通道关闭"))?;
    for (key, value) in [("model", &req.model), (v.effort, &req.effort)] {
        if value.is_empty() {
            continue;
        }
        let option = SetSessionConfigOptionRequest::new(
            id.clone(),
            key,
            SessionConfigOptionValue::value_id(value.clone()),
        );
        let answer = cx
            .send_request(option)
            .block_task()
            .await
            .map_err(protocol("session/set_config_option"))?;
        current = json!(answer.config_options);
        if updates::selection(&current, key) != Some(value.as_str()) {
            return Err(Fault::unavailable(format!("厂商没有接受 {key} 选择")));
        }
    }
    if !req.tools.is_empty() {
        timeout(Duration::from_secs(15), async {
            while !wire.updates.ready.load(Ordering::Acquire) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .map_err(|_| Fault::unavailable("iwork 协作工具未加载，请检查同名 MCP 或 CLI 版本"))?;
    }
    if !caps.prompt_capabilities.image && !req.images.is_empty() {
        return Err(Fault::invalid("当前厂商不接受图片"));
    }
    channel
        .signal(Signal::Started {
            session: id.0.to_string(),
            model: updates::selection(&current, "model")
                .unwrap_or_default()
                .into(),
            models: updates::choices(&current, "model"),
            efforts: updates::choices(&current, v.effort),
            images: caps.prompt_capabilities.image,
        })
        .await?;
    Ok(id)
}

async fn prompt<C: Channel>(
    wire: &Wire,
    id: &SessionId,
    request: SessionRequest,
    channel: &C,
) -> Result<()> {
    let mut content = vec![ContentBlock::Text(TextContent::new(request.input))];
    for (mime, data) in request.images {
        content.push(ContentBlock::Image(ImageContent::new(
            STANDARD.encode(data),
            mime,
        )))
    }
    wire.updates.live.store(true, Ordering::Release);
    let turn = PromptRequest::new(id.clone(), content);
    let result = wire
        .cx
        .send_request(turn)
        .block_task()
        .await
        .map_err(protocol("session/prompt"))?;
    if let Some(usage) = result.usage {
        channel
            .signal(Signal::Usage(Usage {
                input: usage.input_tokens,
                output: usage.output_tokens,
                cached: usage.cached_read_tokens.unwrap_or(0),
                total: usage.total_tokens,
            }))
            .await?;
    }
    wire.updates.drain().await?;
    match result.stop_reason {
        StopReason::EndTurn => Ok(()),
        StopReason::Cancelled => Err(Fault::new(Code::Cancelled, "厂商已停止本轮")),
        other => Err(Fault::unavailable(format!("厂商结束本轮，原因 {other:?}"))),
    }
}
