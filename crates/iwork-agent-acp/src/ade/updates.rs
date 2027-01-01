//! 扩展通知与原始事件共用有序入口。加载回放不重复写入执行记录。
use super::activity::Activity;
use super::plans::Plans;
use iwork_domain::ade::{Fault, Result, Usage};
use iwork_ports::ade::{Channel, Signal};
use serde_json::Value;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::watch;

#[derive(Default)]
pub struct Updates {
    pub live: AtomicBool,
    pub ready: AtomicBool,
    pub cancelling: AtomicBool,
    root: OnceLock<String>,
    plans: std::sync::Mutex<Plans>,
    work: watch::Sender<Activity>,
    pub problem: watch::Sender<Option<Fault>>,
}

impl Updates {
    fn plans(&self) -> Result<std::sync::MutexGuard<'_, Plans>> {
        self.plans
            .lock()
            .map_err(|_| Fault::internal("读取原生计划失败"))
    }

    pub fn opened(&self, options: &Value) -> Result<()> {
        self.plans()?.opened(options);
        Ok(())
    }

    pub fn begin(&self, id: &str) {
        self.root.get_or_init(|| id.to_owned());
        self.live.store(true, Ordering::Release);
    }

    pub fn request(&self, message: &Value) {
        if message["method"] == "elicitation/create"
            && message.get("id").is_some()
            && self.live.load(Ordering::Acquire)
        {
            self.work
                .send_modify(|w| w.question(&message["id"], &message["params"]));
        }
    }

    pub fn response(&self, line: &str) -> bool {
        if self.work.borrow().awaiting_forms()
            && let Ok(msg) = serde_json::from_str::<Value>(line)
        {
            return self.work.send_if_modified(|w| w.answering(&msg));
        }
        false
    }

    pub fn flushed(&self) {
        self.work.send_modify(Activity::flushed);
    }

    pub async fn drain(&self) -> Result<Option<String>> {
        let mut rx = self.work.subscribe();
        loop {
            let (result, deadline) = {
                let current = rx.borrow_and_update();
                (current.complete(), current.deadline())
            };
            if let Some(result) = result {
                result?;
                let mut prompt = None;
                let mut finished = false;
                self.work.send_if_modified(|current| {
                    // 取得写锁前仍可能出现新的后台活动。
                    finished = current.complete() == Some(Ok(()));
                    if finished && !self.cancelling.load(Ordering::Acquire) {
                        prompt = current.take_followup();
                    }
                    prompt.is_some()
                });
                if finished {
                    return Ok(prompt);
                }
                continue;
            }
            let change = rx.changed();
            match deadline {
                Some(at) => tokio::time::timeout_at(at, change)
                    .await
                    .map_err(|_| Fault::unavailable("提交答复后厂商没有恢复执行，请核对会话"))?,
                None => change.await,
            }
            .map_err(|_| Fault::unavailable("后台活动通道中断"))?;
        }
    }

    pub async fn notice<C: Channel>(
        &self,
        method: &str,
        params: &Value,
        channel: &C,
    ) -> Result<()> {
        if method == "quota/status_update" {
            if let Some(text) = quota(params) {
                channel.signal(Signal::Quota(text)).await?;
            }
            return Ok(());
        }
        if method != "session/update" {
            return Ok(());
        }
        let u = &params["update"];
        let kind = u["sessionUpdate"].as_str().unwrap_or_default();
        let root = self.root.get().is_none_or(|id| params["sessionId"] == *id);
        if kind == "config_option_update"
            && root
            && self.live.load(Ordering::Acquire)
            && let Some(model) = selection(&u["configOptions"], "model")
        {
            channel.signal(Signal::Model(model.into())).await?;
        }
        if kind == "tool_call"
            && u["status"] == "failed"
            && u["content"]
                .to_string()
                .contains("MCP server `iwork` failed")
        {
            return Err(Fault::unavailable(
                "厂商无法挂载 iwork 协作工具，请检查同名服务或适配器版本",
            ));
        }
        if !self.live.load(Ordering::Acquire) {
            return Ok(());
        }
        if matches!(
            kind,
            "plan" | "plan_update" | "plan_removed" | "config_option_update"
        ) {
            let source = if root {
                ""
            } else {
                params["sessionId"]
                    .as_str()
                    .ok_or_else(|| Fault::unavailable("计划通知缺少会话编号"))?
            };
            let signal = self.plans()?.observe(source, u);
            if let Some(signal) = signal {
                channel.signal(signal).await?;
            }
            return Ok(());
        }
        if kind == "state_update" && root || activity(u).is_some() {
            self.work.send_modify(|w| w.notice(u));
        }
        let text = u["content"]["text"].as_str().unwrap_or_default();
        let signal = match kind {
            "token_usage" => {
                let token = &u["usage"];
                let value = |name: &str| token[name].as_u64().unwrap_or_default();
                Signal::Usage(Usage {
                    input: value("inputTokens"),
                    output: value("outputTokens"),
                    cached: value("cachedReadTokens"),
                    total: value("totalTokens"),
                })
            }
            "agent_message_chunk" | "agent_thought_chunk" if !text.is_empty() => Signal::Chunk {
                source: if root {
                    String::new()
                } else {
                    params["sessionId"].as_str().unwrap_or_default().into()
                },
                message: u["messageId"].as_str().unwrap_or_default().into(),
                thought: kind == "agent_thought_chunk",
                text: text.into(),
            },
            "tool_call" | "tool_call_update" => {
                let title = u["title"].as_str().unwrap_or_default();
                let status = u["status"].as_str().unwrap_or_default();
                if title.is_empty() && status.is_empty() {
                    return Ok(());
                }
                Signal::Tool(format!(
                    "{} {} {}",
                    u["toolCallId"].as_str().unwrap_or_default(),
                    title,
                    status
                ))
            }
            _ => return Ok(()),
        };
        channel.signal(signal).await?;
        Ok(())
    }
}

pub(super) fn activity(u: &Value) -> Option<(String, bool)> {
    let kind = u["sessionUpdate"].as_str()?;
    let (field, prefix) = match kind {
        "async_task_spawned" | "async_task_state_update" => ("asyncTaskId", "task"),
        "subagent_spawned" | "subagent_state_update" => ("subagentSessionId", "child"),
        "subagent_update" => ("sessionId", "child"),
        _ => return None,
    };
    let state = u["state"]
        .as_str()
        .or_else(|| u["state"]["type"].as_str())
        .or_else(|| u["state"]["status"].as_str());
    let alive = if kind.ends_with("_spawned") {
        true
    } else {
        match state? {
            "running" | "active" | "stopping" | "in_progress" | "working" | "waiting"
            | "queued" | "starting" => true,
            "completed" | "finished" | "idle" | "ended" | "stopped" | "failed" | "cancelled"
            | "disconnected" | "closed" | "succeeded" => false,
            _ => return None,
        }
    };
    Some((format!("{prefix}:{}", u[field].as_str()?), alive))
}
pub fn selection<'a>(options: &'a Value, id: &str) -> Option<&'a str> {
    options.as_array()?.iter().find(|o| o["configId"] == id)?["currentValue"].as_str()
}

pub fn choices(options: &Value, id: &str) -> Vec<String> {
    let mut result = vec![];
    if let Some(array) = options.as_array()
        && let Some(list) = array
            .iter()
            .find(|o| o["configId"] == id)
            .and_then(|o| o["options"].as_array())
    {
        for item in list {
            let items = item["options"]
                .as_array()
                .map_or(std::slice::from_ref(item), Vec::as_slice);
            result.extend(
                items
                    .iter()
                    .filter_map(|o| o["value"].as_str().map(String::from)),
            );
        }
    }
    result
}

/// 仅提取额度计量值。通知可能包含其他账户信息，不能存整份载荷。
fn quota(value: &Value) -> Option<String> {
    fn collect(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(m) => {
                if let Some(used) = m.get("usedPercent").and_then(Value::as_f64) {
                    let label = match m.get("meterId").and_then(Value::as_str) {
                        Some("primary") => "短周期",
                        Some("secondary") => "长周期",
                        _ => "额度",
                    };
                    out.push(format!("{label}余 {:.0}%", (100. - used).clamp(0., 100.)));
                }
                for x in m.values() {
                    collect(x, out)
                }
            }
            Value::Array(values) => {
                for x in values {
                    collect(x, out)
                }
            }
            _ => {}
        }
    }
    let mut items = vec![];
    collect(value, &mut items);
    (!items.is_empty()).then(|| items.join(" · "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeSet;
    #[test]
    fn r6_background_shell_and_child_have_distinct_lifecycles() {
        let mut open = BTreeSet::new();
        for (n,u) in [
            json!({"sessionUpdate":"async_task_spawned","asyncTaskId":"one"}),
            json!({"sessionUpdate":"subagent_spawned","subagentSessionId":"one"}),
            json!({"sessionUpdate":"async_task_state_update","asyncTaskId":"one","state":"completed"}),
            json!({"sessionUpdate":"subagent_state_update","subagentSessionId":"one","state":"failed"})
        ].iter().enumerate(){
            let (id,alive)=activity(u).unwrap();
            if alive{open.insert(id);}else{open.remove(&id);}
            assert_eq!(open.len(),[1,2,1,0][n]);
        }
    }
    #[test]
    fn a3_only_meter_percentages_survive() {
        let raw = json!({"info":"private","meters":[{"meterId":"primary","usedPercent":7.0}]});
        assert_eq!(quota(&raw).unwrap(), "短周期余 93%");
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;
    use serde_json::json;
    use std::time::Duration;
    use tokio::time::timeout;

    struct Observer;
    #[derive(Default)]
    struct Plans(std::sync::Mutex<Vec<(String, String, String)>>);
    impl Channel for Plans {
        async fn signal(&self, signal: Signal) -> Result<Value> {
            if let Signal::Plan {
                source,
                message,
                text,
            } = signal
            {
                self.0.lock().unwrap().push((source, message, text));
            }
            Ok(Value::Null)
        }
        async fn cancelled(&self) {
            std::future::pending::<()>().await
        }
    }

    #[tokio::test]
    async fn r6_plan_snapshots_keep_only_new_text_and_distinguish_edits_and_children() {
        let updates = Updates::default();
        let seen = Plans::default();
        let report = |source: &str, text: &str| {
            json!({"sessionId":source, "update":{
                "sessionUpdate":"plan_update","plan":{"type":"markdown","planId":"one","content":text}
            }})
        };
        updates
            .notice("session/update", &report("s", "回放"), &seen)
            .await
            .unwrap();
        updates.begin("s");
        for (source, text) in [
            ("s", "甲"),
            ("c", "并行"),
            ("s", "甲乙"),
            ("s", "甲乙"),
            ("s", "修订版"),
            ("c", "并行。"),
        ] {
            updates
                .notice("session/update", &report(source, text), &seen)
                .await
                .unwrap();
        }
        let rows = seen.0.lock().unwrap();
        assert_eq!(
            rows.iter()
                .map(|(s, _, text)| (s.as_str(), text.as_str()))
                .collect::<Vec<_>>(),
            [
                ("", "甲"),
                ("c", "并行"),
                ("", "乙"),
                ("", "修订版"),
                ("c", "。")
            ]
        );
        assert!(!rows[0].1.is_empty());
        assert_eq!(rows[0].1, rows[2].1);
        assert_ne!(rows[0].1, rows[3].1);
        assert_eq!(rows[1].1, rows[4].1);
    }

    #[tokio::test]
    async fn r6_plan_modes_and_step_lists_are_notes_not_prompts() {
        let updates = Updates::default();
        let seen = Plans::default();
        updates.begin("s");
        let mode = |current: &str| {
            json!({"sessionUpdate":"config_option_update","configOptions":[
                {"configId":"collaboration_mode","currentValue":current}
            ]})
        };
        for (source, u) in [
            ("s", mode("default")),
            ("s", mode("plan")),
            ("s", mode("plan")),
            ("c", mode("default")),
            (
                "s",
                json!({"sessionUpdate":"plan_update","plan":{"type":"items","planId":"steps",
                "entries":[{"status":"completed","content":"整理"},{"status":"in_progress","content":"验证"}]}}),
            ),
            (
                "s",
                json!({"sessionUpdate":"plan_removed","planId":"steps"}),
            ),
            ("s", mode("default")),
        ] {
            updates
                .notice(
                    "session/update",
                    &json!({"sessionId":source,"update":u}),
                    &seen,
                )
                .await
                .unwrap();
        }
        let rows = seen.0.lock().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].2, "已进入计划模式");
        assert_eq!(rows[1].2, "- 已完成 · 整理\n- 进行中 · 验证");
        assert_eq!(rows[2].2, "已退出计划模式");
    }

    impl Channel for Observer {
        async fn signal(&self, _: Signal) -> Result<Value> {
            Ok(Value::Null)
        }
        async fn cancelled(&self) {
            std::future::pending::<()>().await
        }
    }

    #[tokio::test]
    async fn v2_r6_preserves_message_identity_but_not_prior_session_replay() {
        #[derive(Default)]
        struct Collect(std::sync::Mutex<Vec<(String, String, bool, String)>>);
        impl Channel for Collect {
            async fn signal(&self, s: Signal) -> Result<Value> {
                let Signal::Chunk {
                    source,
                    message,
                    thought,
                    text,
                } = s
                else {
                    panic!("只应收到正文")
                };
                self.0
                    .lock()
                    .unwrap()
                    .push((source, message, thought, text));
                Ok(Value::Null)
            }
            async fn cancelled(&self) {
                std::future::pending::<()>().await
            }
        }
        let output = Collect::default();
        let updates = Updates::default();
        for (session, kind, number) in [
            ("old", "agent_message_chunk", None),
            ("main", "agent_message_chunk", Some("v2")),
            ("child", "agent_message_chunk", Some("v2")),
            ("main", "agent_thought_chunk", None),
        ] {
            if session == "main" {
                updates.begin("main");
            }
            let input = json!({"sessionId":session,"update":{"messageId":number,
                "sessionUpdate":kind,"content":{"type":"text","text":"片段"}}});
            updates
                .notice("session/update", &input, &output)
                .await
                .unwrap();
        }
        let got = output.0.into_inner().unwrap();
        assert_eq!(
            got,
            [
                ("".into(), "v2".into(), false, "片段".into()),
                ("child".into(), "v2".into(), false, "片段".into()),
                ("".into(), "".into(), true, "片段".into()),
            ]
        );
    }

    #[tokio::test]
    async fn r6_idle_before_background_terminal_exit_is_not_turn_completion() {
        let updates = Updates::default();
        updates.begin("s");
        for event in [
            json!({"sessionUpdate":"state_update","state":"running","background":[]}),
            json!({"sessionUpdate":"state_update","state":"idle","stopReason":"end_turn",
                 "background":[{"type":"terminal","terminalId":"x"}]}),
        ] {
            updates
                .notice(
                    "session/update",
                    &json!({"sessionId":"s","update":event}),
                    &Observer,
                )
                .await
                .unwrap();
            assert!(
                timeout(Duration::from_millis(10), updates.drain())
                    .await
                    .is_err(),
                "前台尚未结束或后台终端未退出时不能释放名额"
            );
        }
        updates
            .notice(
                "session/update",
                &json!({"sessionId":"s","update":{
            "sessionUpdate":"state_update","state":"idle","background":[]}}),
                &Observer,
            )
            .await
            .unwrap();
        timeout(Duration::from_secs(1), updates.drain())
            .await
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn i5_r6_decline_respects_background_and_cancellation() {
        for cancel in [false, true] {
            let updates = Updates::default();
            updates.begin("s");
            updates.request(&json!({"id":42,"method":"elicitation/create","params":{
                "message":"代号","_meta":{"codex":{"delivery":"async"}}
            }}));
            let state = |background: Value| {
                json!({"sessionId":"s","update":{
                "sessionUpdate":"state_update","state":"idle","stopReason":"end_turn","background":background}})
            };
            updates
                .notice(
                    "session/update",
                    &state(json!([{"type":"terminal","terminalId":"x"}])),
                    &Observer,
                )
                .await
                .unwrap();
            assert!(updates.response(r#"{"id":42,"result":{"action":"decline"}}"#));
            updates.flushed();
            assert!(
                timeout(Duration::from_millis(10), updates.drain())
                    .await
                    .is_err()
            );
            updates.cancelling.store(cancel, Ordering::Release);
            updates
                .notice("session/update", &state(json!([])), &Observer)
                .await
                .unwrap();
            let next = timeout(Duration::from_secs(1), updates.drain())
                .await
                .unwrap()
                .unwrap();
            if cancel {
                assert!(next.is_none());
            } else {
                assert!(next.unwrap().contains("代号"));
                assert!(updates.work.borrow().complete().is_none());
            }
        }
    }

    #[tokio::test]
    async fn r6_child_idle_cannot_finish_the_parent_or_replay_a_form() {
        let updates = Updates::default();
        updates.request(&json!({"id":0,"method":"elicitation/create"}));
        assert!(!updates.work.borrow().awaiting_forms());
        updates.begin("parent");
        updates
            .notice(
                "session/update",
                &json!({"sessionId":"child","update":{
            "sessionUpdate":"state_update","state":"idle","stopReason":"end_turn"}}),
                &Observer,
            )
            .await
            .unwrap();
        assert!(updates.work.borrow().complete().is_none());
        updates.request(&json!({"id":0,"method":"elicitation/create"}));
        updates
            .notice(
                "session/update",
                &json!({"sessionId":"parent","update":{
            "sessionUpdate":"state_update","state":"idle","stopReason":"end_turn"}}),
                &Observer,
            )
            .await
            .unwrap();
        assert!(updates.work.borrow().complete().is_none());
        assert!(!updates.response(r#"{"id":0,"method":"session/prompt"}"#));
        assert!(updates.response(r#"{"id":0,"result":{"action":"decline"}}"#));
        assert!(updates.work.borrow().complete().is_none());
        updates.flushed();
        assert_eq!(updates.work.borrow().complete(), Some(Ok(())));
    }
}
