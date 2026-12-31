//! 复用 SDK 的请求派发。适配器还会发出 SDK 没有建模的后台活动通知，按线上顺序先消费通知。
use super::{mcp, updates::Updates};
use crate::frame::read_frame;
use crate::process::Pipes;
use agent_client_protocol::v1::{ConnectionTo, schema::*};
use agent_client_protocol::{Agent, Client, Lines};
use iwork_domain::ade::{Fault, Result};
use iwork_ports::ade::{Channel, Signal};
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::sync::oneshot;

pub struct Wire {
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
    let incoming = futures::stream::unfold(
        (BufReader::new(stdout), updates.clone(), channel.clone()),
        |(mut reader, state, channel)| async move {
            loop {
                let result = read_frame(&mut reader, super::FRAME_LIMIT).await;
                let line = match result {
                    Ok(Some(line)) => line,
                    Ok(None) => return None,
                    Err(error) => return Some((Err(error), (reader, state, channel))),
                };
                if let Ok(v) = serde_json::from_str::<Value>(&line)
                    && v.get("id").is_none()
                    && let Some(method) = v["method"].as_str()
                {
                    if let Err(e) = state.notice(method, &v["params"], channel.as_ref()).await {
                        state.problem.send_replace(Some(e));
                    }
                    continue;
                }
                return Some((Ok(line), (reader, state, channel)));
            }
        },
    );
    let outgoing = futures::sink::unfold(stdin, |mut w, line: String| async move {
        w.write_all(line.as_bytes()).await?;
        w.write_all(b"\n").await?;
        w.flush().await?;
        Ok::<_, std::io::Error>(w)
    });
    let lines = Lines::new(Box::pin(outgoing), Box::pin(incoming));
    let (tx, rx) = oneshot::channel();
    let (stop, stopped) = oneshot::channel();
    let tools = Arc::new(tools);
    let mcp_channel = channel.clone();
    let shared = updates.clone();
    let builder = Client
        .v1()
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
                cx.spawn(async move {
                    let value = json!(req);
                    let result = if value["mode"] == "url" {
                        None
                    } else {
                        channel.signal(Signal::Question(value)).await.ok()
                    };
                    let answer = result
                        .and_then(|v| serde_json::from_value(v).ok())
                        .unwrap_or_else(|| {
                            CreateElicitationResponse::new(ElicitationAction::Cancel)
                        });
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
        cx,
        updates,
        _stop: stop,
    })
}
