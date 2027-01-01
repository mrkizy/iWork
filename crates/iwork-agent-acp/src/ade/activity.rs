//! 回合属于主会话。只有主会话报告 idle 且后台工作与问题均已清空，才可以关闭连接。
use iwork_domain::ade::{Code, Fault, Result};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;
use tokio::time::Instant;

const START_LIMIT: Duration = Duration::from_secs(90);

#[derive(Clone, Copy)]
enum Start {
    // 已发送的提示或异步答复必须获厂商接收。
    Requested(Instant),
    // 最后一项后台工作退出后，厂商可能自行开始一轮回报。见 ADR 0070。
    Autonomous(Instant),
}

#[derive(Default)]
pub(super) struct Activity {
    pub(super) autonomous_results: bool,
    idle: bool,
    terminal: Option<Result<()>>,
    background: bool,
    extensions: BTreeSet<String>,
    forms: BTreeMap<String, Option<String>>,
    // 空闲时的异步拒答只回到适配器。等所有问题和后台工作都结束，再向本会话交代结果。
    declined: Vec<String>,
    flushing: bool,
    pending_start: Option<Start>,
}

impl Activity {
    pub(super) fn notice(&mut self, u: &Value) {
        if let Some((id, alive)) = super::updates::activity(u) {
            if alive {
                self.extensions.insert(id);
            } else {
                self.extensions.remove(&id);
            }
        }
        if u["sessionUpdate"] != "state_update" {
            return;
        }
        let had_background = self.background;
        if let Some(items) = u["background"].as_array() {
            self.background = !items.is_empty();
        }
        let reason = u["stopReason"].as_str();
        if matches!(self.pending_start, Some(Start::Autonomous(_)))
            && (self.background || reason.is_some())
        {
            self.pending_start = None;
        }
        match u["state"].as_str() {
            Some("idle") => {
                if let Some(reason) = reason {
                    self.terminal = Some(outcome(reason, &u["error"]));
                } else if self.autonomous_results
                    && self.idle
                    && had_background
                    && !self.background
                    && self.pending_start.is_none()
                    && matches!(self.terminal, Some(Ok(())))
                {
                    // 空列表只是后台快照。后续的 running 比它晚到，期间不能断开连接或催交。
                    self.pending_start = Some(Start::Autonomous(Instant::now() + START_LIMIT));
                }
                self.idle = true;
            }
            Some("running" | "requires_action") => {
                self.idle = false;
                self.terminal = None;
                self.pending_start = None;
            }
            _ => self.idle = false,
        }
    }

    pub(super) fn question(&mut self, id: &Value, params: &Value) {
        self.forms.insert(
            id.to_string(),
            (params["_meta"]["codex"]["delivery"] == "async")
                .then(|| params["message"].as_str().unwrap_or_default().to_owned()),
        );
    }

    // 写端串行发送响应。预登记下一轮，防止另一端先发 running。但连接不能在写完前结束。
    pub(super) fn answering(&mut self, message: &Value) -> bool {
        if message.get("method").is_some() {
            return false;
        }
        let Some(asynchronous) = self.forms.remove(&message["id"].to_string()) else {
            return false;
        };
        self.flushing = true;
        if let Some(question) = asynchronous
            && self.idle
        {
            match message["result"]["action"].as_str() {
                Some("accept") => self.expect_turn(),
                Some("decline") => self.declined.push(question),
                _ => {}
            }
        }
        true
    }

    fn expect_turn(&mut self) {
        self.pending_start = Some(Start::Requested(Instant::now() + START_LIMIT));
    }

    pub(super) fn resume(&mut self) -> Result<()> {
        if self.complete() != Some(Ok(())) || !self.declined.is_empty() {
            return Err(Fault::conflict("厂商会话尚未空闲，不能继续下一回合"));
        }
        self.idle = false;
        self.terminal = None;
        self.expect_turn();
        Ok(())
    }

    pub(super) fn take_followup(&mut self) -> Option<String> {
        if self.declined.is_empty() || self.complete() != Some(Ok(())) {
            return None;
        }
        let replies: Vec<_> = self
            .declined
            .drain(..)
            .map(
                |question| serde_json::json!({"question":question,"response":{"action":"decline"}}),
            )
            .collect();
        self.idle = false;
        self.terminal = None;
        self.expect_turn();
        Some(format!(
            "[iWork 系统消息]\n用户选择了「不回答」。以下是原问题及答复。\n{}",
            Value::Array(replies)
        ))
    }

    pub(super) fn flushed(&mut self) {
        self.flushing = false;
    }

    pub(super) fn awaiting_forms(&self) -> bool {
        !self.forms.is_empty()
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        self.pending_start.map(|start| match start {
            Start::Requested(at) | Start::Autonomous(at) => at,
        })
    }

    pub(super) fn expire(&mut self, at: Instant) -> Result<()> {
        // 计时器和通知可能同时就绪，只处理当时订阅的那次等待。
        match self.pending_start {
            Some(Start::Requested(expected)) if expected == at => {
                return Err(Fault::unavailable("提交答复后厂商没有恢复执行，请核对会话"));
            }
            Some(Start::Autonomous(expected)) if expected == at => self.pending_start = None,
            _ => {}
        }
        Ok(())
    }

    pub(super) fn complete(&self) -> Option<Result<()>> {
        if !self.idle
            || self.background
            || !self.extensions.is_empty()
            || self.flushing
            || self.awaiting_forms()
            || self.pending_start.is_some()
        {
            return None;
        }
        Some(
            self.terminal
                .clone()
                .unwrap_or_else(|| Err(Fault::unavailable("厂商没有给出有效的回合结束原因"))),
        )
    }
}

// 错误正文可能包含账户资料，只以协议码分类。
fn outcome(reason: &str, error: &Value) -> Result<()> {
    match reason {
        "end_turn" => Ok(()),
        "cancelled" => Err(Fault::new(Code::Cancelled, "厂商已停止本轮")),
        "max_tokens" | "max_turn_requests" => Err(Fault::unavailable("已达到厂商的回合上限")),
        "refusal" => Err(Fault::unavailable("厂商拒绝了本轮请求")),
        "error" if error["code"] == -32000 => Err(Fault::unavailable("需要通过厂商 CLI 登录")),
        "error" => Err(Fault::unavailable("厂商执行本轮时报告错误")),
        _ => Err(Fault::unavailable("厂商没有给出有效的回合结束原因")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r4_parked_idle_cannot_complete_a_resumed_turn() {
        let mut w = Activity::default();
        assert!(w.resume().is_err());
        idle(&mut w);
        w.question(&json!(1), &json!({}));
        assert!(w.resume().is_err());
        assert!(w.answering(&json!({"id":1,"result":{}})));
        assert!(w.resume().is_err());
        w.flushed();
        assert_eq!(w.complete(), Some(Ok(())));
        w.resume().unwrap();
        assert_eq!(w.complete(), None);
        idle(&mut w);
        assert_eq!(w.complete(), None);
        w.notice(&json!({"sessionUpdate":"state_update","state":"running"}));
        assert_eq!(w.complete(), None);
        idle(&mut w);
        assert_eq!(w.complete(), Some(Ok(())));
    }
    use serde_json::json;

    fn idle(w: &mut Activity) {
        w.notice(&json!({"sessionUpdate":"state_update","state":"idle","stopReason":"end_turn","background":[]}));
    }

    proptest::proptest! {
        #[test]
        fn r6_repeated_snapshots_and_late_deadlines_cannot_end_a_new_cycle(
            counts in proptest::collection::vec(0u8..7, 1..17)
        ) {
            let mut w = Activity { autonomous_results: true, ..Activity::default() };
            let active = json!({"sessionUpdate":"state_update","state":"running","background":[]});
            let queued = json!({"sessionUpdate":"state_update","state":"idle","stopReason":"end_turn",
                "background":[{"type":"terminal","terminalId":"t"}]});
            let drained = json!({"sessionUpdate":"state_update","state":"idle","background":[]});
            w.notice(&active);
            for repeats in counts {
                w.notice(&queued);
                proptest::prop_assert!(w.deadline().is_none());
                w.notice(&drained);
                let deadline = w.deadline().expect("等待后台回报");
                for _ in 0..repeats {
                    w.notice(&drained);
                    proptest::prop_assert_eq!(w.deadline(), Some(deadline));
                    proptest::prop_assert_eq!(w.complete(), None);
                }
                w.notice(&active);
                w.expire(deadline).unwrap();
                proptest::prop_assert!(w.deadline().is_none());
                proptest::prop_assert_eq!(w.complete(), None);
            }
            idle(&mut w);
            proptest::prop_assert_eq!(w.complete(), Some(Ok(())));
        }
    }

    #[test]
    fn r6_async_answer_opens_a_new_turn_after_the_first_idle() {
        let mut w = Activity::default();
        w.question(
            &json!("q"),
            &json!({"_meta":{"codex":{"delivery":"async"}}}),
        );
        idle(&mut w);
        assert!(w.complete().is_none());
        w.answering(&json!({"id":"other","result":{"action":"accept"}}));
        assert!(w.awaiting_forms());
        w.answering(&json!({"id":"q","result":{"action":"accept"}}));
        w.flushed();
        assert!(!w.awaiting_forms());
        assert!(w.deadline().is_some());
        assert!(w.complete().is_none());
        w.notice(&json!({"sessionUpdate":"state_update","state":"running","background":[]}));
        assert!(w.deadline().is_none());
        assert!(w.complete().is_none());
        idle(&mut w);
        assert_eq!(w.complete(), Some(Ok(())));
    }

    #[test]
    fn r6_a_declined_idle_question_and_a_reply_while_running_do_not_start_phantom_turns() {
        let mut w = Activity::default();
        let meta = json!({"_meta":{"codex":{"delivery":"async"}}});
        w.question(&json!(1), &meta);
        w.question(&json!("1"), &meta);
        w.answering(&json!({"id":1,"result":{"action":"accept"}}));
        w.flushed();
        assert!(w.deadline().is_none());
        idle(&mut w);
        assert!(w.complete().is_none());
        w.answering(&json!({"id":"1","result":{"action":"decline"}}));
        assert!(w.complete().is_none(), "写入连接前不得提前关闭会话");
        w.flushed();
        assert_eq!(w.complete(), Some(Ok(())));
    }

    #[test]
    fn i5_r6_idle_declines_resume_once_with_original_questions_after_flush() {
        let mut w = Activity::default();
        idle(&mut w);
        for (number, title) in [(1, "山坡招牌"), (2, "雨棚代号")] {
            w.question(
                &json!(number),
                &json!({"message":title,"_meta":{"codex":{"delivery":"async"}}}),
            );
        }
        for number in [1, 2] {
            assert!(w.answering(&json!({"id":number,"result":{"action":"decline"}})));
            assert!(w.take_followup().is_none());
            w.flushed();
            if number == 1 {
                assert!(w.take_followup().is_none());
            }
        }
        let notice = w.take_followup().expect("空闲时拒答须送回原会话");
        assert!(notice.starts_with("[iWork 系统消息]"));
        assert!(notice.contains("山坡招牌") && notice.contains("雨棚代号"));
        assert_eq!(notice.matches(r#""action":"decline""#).count(), 2);
        assert!(w.complete().is_none());
        assert!(w.deadline().is_some());
        assert!(w.take_followup().is_none());
        w.notice(&json!({"sessionUpdate":"state_update","state":"running"}));
        idle(&mut w);
        assert_eq!(w.complete(), Some(Ok(())));
        assert!(w.take_followup().is_none());
    }

    #[test]
    fn r6_never_reprompt_for_a_sync_or_running_reply_or_a_failed_turn() {
        for (asynchronous, running, outcome) in [
            (false, false, "end_turn"),
            (true, true, "end_turn"),
            (true, false, "cancelled"),
        ] {
            let mut w = Activity::default();
            if !running {
                w.notice(
                    &json!({"sessionUpdate":"state_update","state":"idle","stopReason":outcome}),
                );
            }
            let delivery = if asynchronous { "async" } else { "sync" };
            w.question(
                &json!("q"),
                &json!({"_meta":{"codex":{"delivery":delivery}}}),
            );
            assert!(w.answering(&json!({"id":"q","result":{"action":"decline"}})));
            w.flushed();
            if running {
                idle(&mut w);
            }
            assert!(w.take_followup().is_none());
        }
    }

    #[test]
    fn v2_errors_and_unknown_states_do_not_turn_into_success() {
        let mut w = Activity::default();
        for reason in ["maximum", "cancelled", "error", "max_tokens", "refusal"] {
            w.notice(&json!({"sessionUpdate":"state_update","state":"idle","stopReason":reason,"background":[]}));
            assert!(w.complete().unwrap().is_err());
        }
        w.notice(&json!({"sessionUpdate":"state_update","state":"unknown"}));
        assert!(w.complete().is_none());
    }

    #[test]
    fn v1_claude_auth_failure_retains_only_the_login_instruction() {
        let mut w = Activity::default();
        w.notice(
            &json!({"sessionUpdate":"state_update","state":"idle","stopReason":"error",
            "error":{"code":-32000,"message":"private"}}),
        );
        w.notice(&json!({"sessionUpdate":"state_update","state":"idle","background":[]}));
        let err = w.complete().unwrap().unwrap_err();
        assert!(err.message.contains("登录"));
        assert!(!err.message.contains("private"));
    }
}
