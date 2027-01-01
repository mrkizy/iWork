//! f6c1b964 正式包与原版 ACP 的差异。只在测试里快进时钟，真实顺序见 ADR 0070。
use super::*;
use crate::ade::provider::vendor;
use tokio::time::{Instant, advance};

const SECOND: Duration = Duration::from_secs(1);

fn session(name: &str) -> Updates {
    let u = Updates::default();
    u.opened(&json!([]), vendor(name).unwrap()).unwrap();
    u.begin("root");
    u
}

async fn state(u: &Updates, source: &str, state: &str, background: Value, stop: Option<&str>) {
    let mut event = json!({
        "sessionUpdate":"state_update", "state":state, "background":background,
    });
    if let Some(reason) = stop {
        event["stopReason"] = json!(reason);
    }
    u.notice(
        "session/update",
        &json!({"sessionId":source,"update":event}),
        &Observer,
    )
    .await
    .unwrap();
}

async fn finish_last(u: &Updates, item: Value) {
    state(u, "root", "running", json!([]), None).await;
    state(u, "root", "running", json!([item]), None).await;
    state(u, "root", "idle", json!([item]), Some("end_turn")).await;
    assert!(
        timeout(120 * SECOND, u.drain()).await.is_err(),
        "活动中的后台工作没有结束时限"
    );
    state(u, "root", "idle", json!([]), None).await;
}

#[tokio::test(start_paused = true)]
async fn r6_retains_native_result_cycle_after_the_last_background_snapshot() {
    for item in [
        json!({"type":"terminal","terminalId":"x"}),
        json!({"type":"subagent","sessionId":"child"}),
        json!({"type":"tool_call","toolCallId":"call"}),
    ] {
        let u = session("claude");
        finish_last(&u, item).await;
        assert!(
            timeout(SECOND, u.drain()).await.is_err(),
            "清空列表不代表回报已结束"
        );
        state(&u, "child", "idle", json!([]), Some("end_turn")).await;
        assert!(timeout(12 * SECOND, u.drain()).await.is_err());
        assert!(u.resume().is_err());
        state(&u, "root", "running", json!([]), None).await;
        assert!(
            timeout(130 * SECOND, u.drain()).await.is_err(),
            "首包到达后不能继续计算启动超时"
        );
        state(&u, "root", "idle", json!([]), Some("end_turn")).await;
        assert_eq!(timeout(SECOND, u.drain()).await.unwrap(), Ok(None));
        u.resume().unwrap();
        assert!(u.resume().is_err());
    }
}

#[tokio::test(start_paused = true)]
async fn r6_silent_background_exit_has_a_bounded_wait_that_duplicates_cannot_extend() {
    let u = session("claude");
    finish_last(&u, json!({"type":"terminal","terminalId":"x"})).await;
    let begin = Instant::now();
    advance(60 * SECOND).await;
    state(&u, "root", "idle", json!([]), None).await;
    assert!(timeout(29 * SECOND, u.drain()).await.is_err());
    assert_eq!(timeout(2 * SECOND, u.drain()).await.unwrap(), Ok(None));
    assert!(begin.elapsed() >= 90 * SECOND);
    u.resume().unwrap();
    assert!(timeout(89 * SECOND, u.drain()).await.is_err());
    assert!(
        timeout(2 * SECOND, u.drain()).await.unwrap().is_err(),
        "主动提示没有启动仍然是错误"
    );
}

#[tokio::test(start_paused = true)]
async fn r6_a_new_background_job_and_a_question_each_prevent_a_premature_end() {
    let u = session("claude");
    finish_last(&u, json!({"type":"terminal","terminalId":"x"})).await;
    advance(70 * SECOND).await;
    state(
        &u,
        "root",
        "idle",
        json!([{"type":"terminal","terminalId":"y"}]),
        None,
    )
    .await;
    assert!(timeout(140 * SECOND, u.drain()).await.is_err());
    state(&u, "root", "idle", json!([]), None).await;
    assert!(timeout(65 * SECOND, u.drain()).await.is_err());
    state(&u, "root", "requires_action", json!([]), None).await;
    u.request(&json!({"id":41,"method":"elicitation/create","params":{"message":"确认"}}));
    assert!(timeout(130 * SECOND, u.drain()).await.is_err());
    assert!(u.response(r#"{"id":41,"result":{"action":"accept"}}"#));
    state(&u, "root", "idle", json!([]), Some("end_turn")).await;
    assert!(timeout(SECOND, u.drain()).await.is_err());
    u.flushed();
    assert_eq!(timeout(SECOND, u.drain()).await.unwrap(), Ok(None));
}

#[tokio::test(start_paused = true)]
async fn r6_no_artificial_wait_for_unrelated_or_failed_foreground_turns() {
    for vendor in ["claude", "codex"] {
        let u = session(vendor);
        state(&u, "root", "running", json!([]), None).await;
        state(&u, "root", "idle", json!([]), Some("end_turn")).await;
        assert_eq!(timeout(SECOND, u.drain()).await.unwrap(), Ok(None));
        for end in ["cancelled", "error", "refusal"] {
            let u = session(vendor);
            state(
                &u,
                "root",
                "idle",
                json!([{"type":"terminal","terminalId":"x"}]),
                Some(end),
            )
            .await;
            state(&u, "root", "idle", json!([]), None).await;
            assert!(timeout(SECOND, u.drain()).await.unwrap().is_err());
            let u = session(vendor);
            finish_last(&u, json!({"type":"subagent","sessionId":"c"})).await;
            state(&u, "root", "idle", json!([]), Some(end)).await;
            assert!(timeout(SECOND, u.drain()).await.unwrap().is_err());
        }
    }
    let u = session("codex");
    finish_last(&u, json!({"type":"terminal","terminalId":"x"})).await;
    assert_eq!(timeout(SECOND, u.drain()).await.unwrap(), Ok(None));
}
