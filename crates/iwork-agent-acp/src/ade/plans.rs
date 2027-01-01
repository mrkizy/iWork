//! ACP 的计划是完整快照。把同一份计划追加的内容交给已有的执行记录流。
use super::catalog::selection;
use iwork_ports::ade::Signal;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Plans {
    planning: bool,
    serial: u64,
    snapshots: BTreeMap<(String, String), (u64, String)>,
}

impl Plans {
    /// 初始化时只记住厂商报告的当前值，不重放切换记录。
    pub fn opened(&mut self, options: &Value) {
        self.planning = selection(options, "collaboration_mode") == Some("plan");
    }

    pub fn observe(&mut self, source: &str, update: &Value) -> Option<Signal> {
        let kind = update["sessionUpdate"].as_str()?;
        if kind == "config_option_update" && source.is_empty() {
            let enabled = match selection(&update["configOptions"], "collaboration_mode")? {
                "plan" => true,
                "default" => false,
                _ => return None,
            };
            if self.planning == enabled {
                return None;
            }
            self.planning = enabled;
            self.serial += 1;
            return Some(Signal::Plan {
                source: String::new(),
                message: self.serial.to_string(),
                text: if enabled {
                    "已进入计划模式"
                } else {
                    "已退出计划模式"
                }
                .into(),
            });
        }
        let plan = if kind == "plan_update" {
            &update["plan"]
        } else {
            update
        };
        let id = match kind {
            "plan" => "",
            "plan_update" | "plan_removed" => plan["planId"].as_str()?,
            _ => return None,
        };
        let key = (source.to_owned(), id.to_owned());
        if kind == "plan_removed" {
            self.snapshots.remove(&key);
            return None;
        }
        let content = match plan["type"].as_str() {
            Some("markdown") => plan["content"].as_str()?.to_owned(),
            Some("items") | None => steps(plan["entries"].as_array()?),
            _ => return None,
        };
        if content.is_empty() {
            self.snapshots.remove(&key);
            return None;
        }
        // 保留改写前的记录。只有严格延长的版本才能接在原记录上。
        let (number, text) = match self.snapshots.get(&key) {
            Some((_, previous)) if *previous == content => return None,
            Some((number, previous)) if content.starts_with(previous) => {
                (*number, content[previous.len()..].to_owned())
            }
            _ => {
                self.serial += 1;
                (self.serial, content.clone())
            }
        };
        self.snapshots.insert(key, (number, content));
        Some(Signal::Plan {
            source: source.into(),
            message: number.to_string(),
            text,
        })
    }
}

fn steps(entries: &[Value]) -> String {
    entries
        .iter()
        .filter_map(|entry| {
            let content = entry["content"].as_str()?;
            let status = match entry["status"].as_str()? {
                "completed" => "已完成",
                "in_progress" => "进行中",
                "pending" => "待处理",
                other => other,
            };
            Some(format!("- {status} · {content}"))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn r6_resume_does_not_report_an_existing_mode_as_a_new_action() {
        let mut state = Plans::default();
        let config = json!([{"configId":"collaboration_mode","currentValue":"plan"}]);
        state.opened(&config);
        let current = json!({"sessionUpdate":"config_option_update","configOptions":config});
        assert!(state.observe("", &current).is_none());
        let other = json!({"sessionUpdate":"config_option_update","configOptions":[
            {"configId":"mode","currentValue":"agent-full-access"}]});
        assert!(state.observe("", &other).is_none());
        let reset = json!({"sessionUpdate":"config_option_update","configOptions":[
            {"configId":"collaboration_mode","currentValue":"default"}]});
        assert!(
            matches!(state.observe("", &reset), Some(Signal::Plan{text,..}) if text == "已退出计划模式")
        );
    }

    #[test]
    fn r6_removing_a_plan_forgets_its_old_prefix() {
        let mut state = Plans::default();
        let plan = json!({"sessionUpdate":"plan_update","plan":{"type":"markdown","planId":"p","content":"准备"}});
        let removed = json!({"sessionUpdate":"plan_removed","planId":"p"});
        let Some(Signal::Plan { message: first, .. }) = state.observe("", &plan) else {
            panic!()
        };
        assert!(state.observe("", &plan).is_none());
        assert!(state.observe("", &removed).is_none());
        let Some(Signal::Plan { message, text, .. }) = state.observe("", &plan) else {
            panic!()
        };
        assert_ne!(message, first);
        assert_eq!(text, "准备");
    }
}
