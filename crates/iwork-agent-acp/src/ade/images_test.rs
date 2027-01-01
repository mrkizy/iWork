//! 只向原版 SDK 的管道注入请求回复与空闲通知。厂商验收另跑真 CLI。
use super::wire_fixture::{Fixture, connected};
use super::*;
use serde_json::Value;
use tokio::io::AsyncWriteExt;
const DECLINED: &str = "The current model does not support image input";
const ORIGINAL: &str = "请核对两个站点\n附件「站点.png」（image/png）：/files/map\n附件「表.txt」（text/plain）：/files/proof";

async fn exercise(errors: Vec<Value>, with_image: bool) -> (Result<()>, Vec<Value>, Vec<Signal>) {
    let Fixture {
        wire,
        notes,
        receive: mut lines,
        mut send,
        ..
    } = connected().await;
    let id = SessionId::new("weather");
    let mut request = SessionRequest {
        vendor: "codex".into(),
        input: ORIGINAL.into(),
        images: vec![("image/png".into(), vec![1, 2])],
        ..Default::default()
    };
    let content = prompt_content(&mut request, with_image).unwrap();
    let peer = async {
        let mut received = Vec::new();
        while let Some(line) = lines.next_line().await.unwrap() {
            let call: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(call["method"], "session/prompt");
            assert_eq!(call["params"]["sessionId"], "weather");
            let mut response = json!({"jsonrpc":"2.0","id":call["id"]});
            let refusal = errors.get(received.len());
            received.push(call["params"]["prompt"].clone());
            assert!(received.len() <= 3);
            if let Some(error) = refusal {
                response["error"] = error.clone();
            } else {
                response["result"] = json!({"messageId":"weather-note"});
            }
            send.write_all(format!("{response}\n").as_bytes())
                .await
                .unwrap();
            if refusal.is_none() {
                let idle = json!({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"weather","update":{"sessionUpdate":"state_update","state":"idle","stopReason":"end_turn","background":[]}}});
                send.write_all(format!("{idle}\n").as_bytes())
                    .await
                    .unwrap();
            }
        }
        received
    };
    let run = async {
        let result = prompt(
            &wire,
            &id,
            content,
            vendor("codex").unwrap(),
            notes.as_ref(),
        )
        .await;
        drop(wire);
        result
    };
    let (result, received) = timeout(Duration::from_secs(4), async { tokio::join!(run, peer) })
        .await
        .unwrap();
    let notes = std::mem::take(&mut *notes.0.lock().unwrap());
    (result, received, notes)
}

#[tokio::test]
async fn ac33_a2_text_only_model_accepts_exactly_the_original_paths_once() {
    let invalid = json!({"code":-32600,"message":"Invalid request","data":DECLINED});
    let (result, seen, notes) = exercise(vec![invalid], true).await;
    assert_eq!(seen.len(), 2, "{result:?}");
    result.unwrap();
    assert_eq!(seen[0][1]["type"], "image");
    assert_eq!(seen[0][0]["text"], ORIGINAL);
    assert_eq!(seen[1], json!([seen[0][0]]));
    assert!(matches!(&notes[..], [Signal::ImagesByPath]));
}

#[test]
fn ac33_a2_only_retry_a_known_vendor_with_nonempty_text_and_image_copies() {
    let engine = vendor("codex").unwrap();
    let other = vendor("claude").unwrap();
    let text = ContentBlock::Text(TextContent::new(ORIGINAL));
    let empty = ContentBlock::Text(TextContent::new("  "));
    let picture = ContentBlock::Image(ImageContent::new("AAEC", "image/png"));
    let request = [text.clone(), picture.clone(), picture.clone()];
    assert_eq!(path_alternative(engine, &request), Some(text.clone()));
    assert!(path_alternative(other, &request).is_none());
    for content in [
        vec![],
        vec![text.clone()],
        vec![text.clone(), text.clone(), picture.clone()],
        vec![picture.clone(), text],
        vec![empty, picture.clone()],
        vec![picture],
    ] {
        assert!(path_alternative(engine, &content).is_none());
    }
}

#[tokio::test]
async fn ac33_i5_never_retry_other_rejections_or_lose_an_image_without_its_path() {
    let invalid = json!({"code":-32600,"message":"Invalid request","data":DECLINED});
    for error in [
        json!({"code":-32603,"message":"Invalid request","data":DECLINED}),
        json!({"code":-32600,"message":"Other","data":DECLINED}),
        json!({"code":-32600,"message":"Invalid request","data":{"reason":DECLINED}}),
        json!({"code":-32600,"message":"Invalid request","data":format!("{DECLINED}. Extra info")}),
        json!({"code":-32000,"message":"Login required"}),
    ] {
        let (result, seen, notes) = exercise(vec![error], true).await;
        assert!(result.is_err() && notes.is_empty());
        assert_eq!(seen.len(), 1);
    }
    let (result, seen, notes) = exercise(vec![invalid.clone()], false).await;
    assert!(result.is_err() && notes.is_empty());
    assert_eq!(seen.len(), 1);
    let (result, seen, notes) = exercise(vec![invalid.clone(), invalid], true).await;
    assert!(result.is_err());
    assert_eq!(seen.len(), 2);
    assert_eq!(notes.len(), 1);
    let (result, seen, notes) = exercise(vec![], true).await;
    result.unwrap();
    assert!(notes.is_empty());
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0][1]["type"], "image");
}
