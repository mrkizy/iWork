//! 空会话不一定推送额度。只读当前 ACP 连接的快照，不需要另一套账户接口。
use super::{Channel, Duration, Result, Signal, Wire, json, timeout};
use agent_client_protocol::UntypedMessage;
use serde_json::Value;

pub(super) async fn read(wire: &Wire, channel: &impl Channel) -> Result<()> {
    let request = UntypedMessage::new("quota/status", json!({}))
        .map_err(|_| super::Fault::internal("无法生成额度请求"))?;
    let response = wire.cx.send_request(request).block_task();
    match timeout(Duration::from_secs(4), response).await {
        Ok(Ok(value)) => {
            if let Some(text) = summary(&value) {
                channel.signal(Signal::Quota(text)).await?;
            }
        }
        Ok(Err(_)) => tracing::warn!("ACP quota request unavailable"),
        Err(_) => tracing::warn!("ACP quota request timed out"),
    }
    Ok(())
}

// 两家固定的 ACP 均返回整数日、小时或分钟。只输出解析出的数字，绝不回显任意标签。
fn period(s: &str) -> Option<String> {
    for (prefix, suffix, unit) in [("P", 'D', "天"), ("PT", 'H', "小时"), ("PT", 'M', "分钟")]
    {
        if let Some(x) = s.strip_prefix(prefix).and_then(|x| x.strip_suffix(suffix))
            && let Ok(n @ 1..) = x.parse::<u32>()
        {
            return Some(format!("{n} {unit}"));
        }
    }
    None
}

fn meter(m: &Value) -> Option<String> {
    let used = m["usedPercent"].as_f64()?;
    let label = m["window"].as_str().and_then(period).unwrap_or_else(|| {
        match m["meterId"].as_str() {
            Some("primary") => "短周期",
            Some("secondary") => "长周期",
            Some("monthly_cap") => "月度额度",
            _ => "额度",
        }
        .to_owned()
    });
    Some(format!("{label}余 {:.0}%", (100. - used).clamp(0., 100.)))
}

pub(super) fn summary(value: &Value) -> Option<String> {
    let pools = match value.get("pools") {
        Some(pools) => pools.as_array()?.as_slice(),
        None => std::slice::from_ref(value),
    };
    let mut items = Vec::new();
    for pool in pools {
        let Some(meters) = pool["meters"].as_array() else {
            continue;
        };
        let text = meters
            .iter()
            .filter_map(meter)
            .collect::<Vec<_>>()
            .join(" · ");
        if !text.is_empty() {
            items.push(if items.is_empty() {
                text
            } else {
                format!("第 {} 组 {text}", items.len() + 1)
            });
        }
    }
    (!items.is_empty()).then(|| items.join(" · "))
}

#[test]
fn a3_independent_windows_clamp_used_percent_and_discard_untrusted_labels() {
    let snapshot = json!({"pools":[
        {"poolId":"account", "meters":[{"meterId":"primary","window":"PT30M","usedPercent":105}]},
        {"poolId":"empty", "meters":[]},
        {"poolId":"private", "meters":[
            {"window":"PT7H private","usedPercent":-1,"label":"private"},
            {"meterId":"seven_day","window":"P7D","usedPercent":99.1}
        ]}
    ]});
    assert_eq!(
        summary(&snapshot).unwrap(),
        "30 分钟余 0% · 第 2 组 额度余 100% · 7 天余 1%"
    );
    assert_eq!(
        summary(&json!({"pools":null,"meters":[{"usedPercent":3}]})),
        None
    );
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::ade::wire_fixture::{Fixture, connected};
    use serde_json::Value;
    use tokio::io::AsyncWriteExt;

    async fn exercise(result: Option<Value>) -> Vec<Signal> {
        let Fixture {
            wire,
            notes,
            mut receive,
            mut send,
            ..
        } = connected().await;
        let peer = async {
            let call: Value =
                serde_json::from_str(&receive.next_line().await.unwrap().unwrap()).unwrap();
            assert_eq!(call["method"], "quota/status");
            assert_eq!(call["params"], json!({}));
            if let Some(body) = result {
                let mut answer = json!({"jsonrpc":"2.0","id":call["id"]});
                answer
                    .as_object_mut()
                    .unwrap()
                    .extend(body.as_object().unwrap().clone());
                send.write_all(format!("{answer}\n").as_bytes())
                    .await
                    .unwrap();
            }
            while let Some(line) = receive.next_line().await.unwrap() {
                let next: Value = serde_json::from_str(&line).unwrap();
                assert_ne!(next["method"], "session/prompt");
                assert_ne!(next["method"], "quota/status");
            }
        };
        let client = async {
            read(&wire, notes.as_ref()).await.unwrap();
            drop(wire);
        };
        timeout(Duration::from_secs(7), async { tokio::join!(client, peer) })
            .await
            .unwrap();
        std::mem::take(&mut *notes.0.lock().unwrap())
    }

    #[tokio::test]
    async fn a3_read_only_status_needs_no_prompt() {
        let payload = json!({"result":{"pools":[{"meters":[{"meterId":"primary","usedPercent":40,"window":"P7D"}]}]}});
        let signals = exercise(Some(payload)).await;
        assert!(matches!(&signals[..],[Signal::Quota(msg)] if msg=="7 天余 60%"));
    }

    #[tokio::test]
    async fn a3_refusal_empty_and_silent_quota_do_not_cost_the_catalog() {
        for reply in [
            Some(json!({"error":{"code":-32601,"message":"private failure"}})),
            Some(json!({"result":{"pools":[]}})),
            None,
        ] {
            assert!(exercise(reply).await.is_empty());
        }
    }
}
