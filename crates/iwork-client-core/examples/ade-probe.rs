//! 仅用于开发机的隔离后台连通性验证。所有决策仍走产品界面。
use iwork_client_core::ade::{Desktop, Result};
use serde_json::{Value, json};
use std::time::Duration;
async fn board(client: &Desktop) -> Result<Value> {
    let data = client.query("board", "", 0, "").await?;
    Ok(serde_json::from_slice(&data).expect("valid board"))
}
#[tokio::main]
async fn main() -> Result<()> {
    let endpoint = std::env::var("IWORK_DEV_ENDPOINT").expect("指定测试端点");
    assert!(endpoint.ends_with("/run/d.sock"));
    let client = Desktop::default();
    let copy = client.clone();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(async move { copy.attach(move |patch| tx.send(patch).is_ok()).await });
    let patch = tokio::time::timeout(Duration::from_secs(12), rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(patch.diagnostic.is_empty(), "{}", patch.diagnostic);
    let view = board(&client).await?;
    println!("head={} providers={}", patch.seq, view["providers"]);
    let action = std::env::args().nth(1).unwrap_or_default();
    if action == "start" {
        assert!(view["projects"].as_object().unwrap().is_empty());
        assert!(view["providers"]["codex"]["available"].as_bool().unwrap());
        let mut s = view["settings"].clone();
        s["vendor"] = json!("codex");
        let key = ulid::Ulid::generate().to_string();
        let r = client
            .command("settings", s.clone(), Some(key.clone()))
            .await?;
        let again = client.command("settings", s, Some(key)).await?;
        assert_eq!(r["seq"], again["seq"]);
        assert_eq!(again["replayed"], true);
        client
            .command("new_project", json!({"name":"dev-check"}), None)
            .await?;
        let file = client
            .upload("接口.txt", b"clamp(value, lower, upper)".to_vec())
            .await?;
        let result=client.command("submit_idea",json!({"text":"在 dev-check 项目里新建代码任务，实现附件指定的 Python 函数，写单元测试。完成后用交付工具提交。","files":[file]}),None).await?;
        println!("accepted={result}");
        for _ in 0..120 {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let b = board(&client).await?;
            if b["tasks"].as_object().unwrap().values().any(|t| {
                matches!(
                    t["status"].as_str(),
                    Some("review_ready" | "failed" | "blocked")
                )
            }) {
                break;
            }
            if b["ideas"]
                .as_object()
                .unwrap()
                .values()
                .any(|i| i["error"] != "")
            {
                break;
            }
        }
    }
    let b = board(&client).await?;
    println!(
        "settings={} projects={} ideas={} tasks={} letters={}",
        b["settings"], b["projects"], b["ideas"], b["tasks"], b["letters"]
    );
    Ok(())
}
