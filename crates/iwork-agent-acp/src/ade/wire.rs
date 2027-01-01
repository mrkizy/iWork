//! 复用 SDK 的请求派发。适配器还会发出 SDK 没有建模的后台活动通知，按线上顺序先消费通知。
use super::{contract, mcp, updates::Updates, wake};
use crate::frame::read_frame;
use crate::process::Pipes;
use agent_client_protocol::v2::{ConnectionTo, schema::*};
use agent_client_protocol::{Agent, Client, Lines};
use iwork_domain::ade::{Fault, Result};
use iwork_ports::ade::{Channel, Signal};
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::sync::oneshot;

pub struct Wire {
    pub connection: u64,
    pub cx: ConnectionTo<Agent>,
    pub updates: Arc<Updates>,
    _stop: oneshot::Sender<()>,
}

pub async fn connect<C: Channel>(pipes: Pipes, channel: Arc<C>, tools: Vec<Value>) -> Result<Wire> {
    let Pipes {
        stdin,
        stdout,
        mut stderr,
    } = pipes;
    tokio::spawn(async move {
        if let Err(e) = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await {
            tracing::warn!(kind=?e.kind(),"adapter stderr closed")
        }
    });
    let updates = Arc::new(Updates::default());
    let connection = contract::next();
    let timing = contract::timing_enabled();
    let incoming = futures::stream::unfold(
        (BufReader::new(stdout), updates.clone(), channel.clone()),
        move |(mut reader, state, channel)| async move {
            loop {
                let waiting = if let Some(meter) = state.wake.setup(&state.live) {
                    match wake::first_byte(&mut reader).await {
                        Ok(window) => Some((meter, window)),
                        Err(error) => return Some((Err(error), (reader, state, channel))),
                    }
                } else {
                    None
                };
                let result = read_frame(&mut reader, super::FRAME_LIMIT).await;
                let arrived = timing.then(std::time::SystemTime::now);
                let line = match result {
                    Ok(Some(line)) => line,
                    Ok(None) => return None,
                    Err(error) => return Some((Err(error), (reader, state, channel))),
                };
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    if let Some((meter, window)) = waiting {
                        meter.incoming(connection, &v, window);
                    }
                    if v.get("id").is_none()
                        && let Some(method) = v["method"].as_str()
                    {
                        if let Some(at) = arrived {
                            contract::received(connection, at, &state, method, &v["params"]);
                        }
                        if let Err(e) = state.notice(method, &v["params"], channel.as_ref()).await {
                            state.problem.send_replace(Some(e));
                        }
                        continue;
                    }
                    // 在读下一行之前登记表单。SDK 异步开始处理请求，idle 可能紧跟请求到达。
                    state.request(&v);
                }
                return Some((Ok(line), (reader, state, channel)));
            }
        },
    );
    let outgoing = futures::sink::unfold(
        (stdin, updates.clone()),
        move |(mut w, state), line: String| async move {
            let tracked = state.response(&line);
            w.write_all(line.as_bytes()).await?;
            w.write_all(b"\n").await?;
            w.flush().await?;
            if let Some(meter) = state.wake.setup(&state.live) {
                meter.outgoing(&line);
            }
            contract::sent(connection, &line);
            if tracked {
                wake::record(connection, "form", 0);
                state.flushed();
            }
            Ok::<_, std::io::Error>((w, state))
        },
    );
    let lines = Lines::new(Box::pin(outgoing), Box::pin(incoming));
    let (tx, rx) = oneshot::channel();
    let (stop, stopped) = oneshot::channel();
    let tools = Arc::new(tools);
    let mcp_channel = channel.clone();
    let shared = updates.clone();
    let forms = updates.clone();
    let builder = Client
        .v2()
        .name("iwork")
        .on_receive_request(
            async move |req: RequestPermissionRequest, responder, _cx| {
                responder.respond(mcp::allow(&req.options))
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |req: MessageMcpRequest, responder, cx: ConnectionTo<Agent>| {
                let channel = mcp_channel.clone();
                let state = shared.clone();
                let tools = tools.clone();
                cx.spawn(async move {
                    let response = mcp::serve(req, channel.as_ref(), &tools, &state.ready).await;
                    responder.respond(response)
                })
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |req: CreateElicitationRequest, responder, cx: ConnectionTo<Agent>| {
                let channel = channel.clone();
                let state = forms.clone();
                cx.spawn(async move {
                    let value = json!(req);
                    let answer = if value["mode"] == "url" {
                        CreateElicitationResponse::new(ElicitationAction::Cancel)
                    } else {
                        channel
                            .signal(Signal::Question(value))
                            .await
                            .and_then(|v| {
                                serde_json::from_value(v)
                                    .map_err(|_| Fault::internal("交互答复不符合 ACP 协议"))
                            })
                            .unwrap_or_else(|fault| {
                                state.problem.send_replace(Some(fault));
                                CreateElicitationResponse::new(ElicitationAction::Cancel)
                            })
                    };
                    responder.respond(answer)
                })
            },
            agent_client_protocol::on_receive_request!(),
        );
    tokio::spawn(async move {
        if builder
            .connect_with(lines, async move |cx: ConnectionTo<Agent>| {
                let _ = tx.send(cx.clone());
                tokio::select! {_=stopped=>{},_=cx.terminated()=>{}}
                Ok(())
            })
            .await
            .is_err()
        {
            tracing::warn!("ACP connection ended")
        }
    });
    let cx = rx
        .await
        .map_err(|_| Fault::unavailable("建立 ACP 连接失败"))?;
    Ok(Wire {
        connection,
        cx,
        updates,
        _stop: stop,
    })
}
