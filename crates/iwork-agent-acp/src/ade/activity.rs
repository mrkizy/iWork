//! 回合属于主会话。只有主会话报告 idle 且后台工作与问题均已清空，才可以关闭连接。
use iwork_domain::ade::{Code, Fault, Result};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;
use tokio::time::Instant;

#[derive(Default)]
pub(super) struct Activity {
    idle: bool,
    terminal: Option<Result<()>>,
    background: bool,
    extensions: BTreeSet<String>,
    forms: BTreeMap<String, bool>,
    flushing: bool,
    // 前台已空闲时接受异步问题，适配器会自行启动续接回合。
    pending_start: Option<Instant>,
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
        if let Some(items) = u["background"].as_array() {
            self.background = !items.is_empty();
        }
        match u["state"].as_str() {
            Some("idle") => {
                self.idle = true;
                if let Some(reason) = u["stopReason"].as_str() {
                    self.terminal = Some(outcome(reason, &u["error"]));
                }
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
            params["_meta"]["codex"]["delivery"] == "async",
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
        if asynchronous && self.idle && message["result"]["action"] == "accept" {
            self.pending_start = Some(Instant::now() + Duration::from_secs(90));
        }
        true
    }

    pub(super) fn flushed(&mut self) {
        self.flushing = false;
    }

    pub(super) fn awaiting_forms(&self) -> bool {
        !self.forms.is_empty()
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        self.pending_start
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
    use serde_json::json;

    fn idle(w: &mut Activity) {
        w.notice(&json!({"sessionUpdate":"state_update","state":"idle","stopReason":"end_turn","background":[]}));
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
