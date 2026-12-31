//! 厂商问题保留原类型。只校验 ACP 表单支持的基础类型和候选约束，不能用字符串替代结构化答复。
use super::*;
use serde_json::json;
use std::collections::BTreeSet;

pub(super) const INTERRUPTED: &str = "runtime_interrupted";

pub fn form_response(answer: &Answer) -> Value {
    if answer.action == "decline" {
        json!({"action":"decline"})
    } else {
        json!({"action":"accept","content":answer.fields})
    }
}

/// 旧连接已关闭。保留与在线返回完全相同的结构化答复，附原问题避免错配。
pub fn restored_form_message(letter: &Letter, answer: &Answer) -> String {
    format!(
        "上次回合中断。以下为用户对原提问的答复，请核对已完成的工作后继续。\n{}",
        json!({"letter_id":letter.id,"question":letter.body,"response":form_response(answer)})
    )
}

fn count_ok(n: usize, spec: &Value, min: &str, max: &str) -> bool {
    spec[min].as_u64().is_none_or(|m| n as u64 >= m)
        && spec[max].as_u64().is_none_or(|m| (n as u64) <= m)
}

fn included(v: &Value, spec: &Value) -> bool {
    spec["enum"].as_array().is_none_or(|a| a.contains(v))
        && ["oneOf", "anyOf"].iter().all(|key| {
            spec[key]
                .as_array()
                .is_none_or(|items| items.iter().any(|i| &i["const"] == v))
        })
}

fn accepts(spec: &Value, v: &Value) -> bool {
    match spec["type"].as_str() {
        Some("boolean") => v.is_boolean(),
        Some("integer" | "number") => v.as_f64().is_some_and(|n| {
            (spec["type"] != "integer" || v.is_u64() || v.is_i64())
                && spec["minimum"].as_f64().is_none_or(|m| n >= m)
                && spec["maximum"].as_f64().is_none_or(|m| n <= m)
        }),
        Some("string") => v.as_str().is_some_and(|s| {
            count_ok(s.chars().count(), spec, "minLength", "maxLength") && included(v, spec)
        }),
        Some("array") => v.as_array().is_some_and(|items| {
            let mut seen = BTreeSet::new();
            count_ok(items.len(), spec, "minItems", "maxItems")
                && items.iter().all(|item| {
                    item.as_str().is_some_and(|s| seen.insert(s)) && included(item, &spec["items"])
                })
        }),
        _ => false,
    }
}

fn blank(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Array(a) => a.is_empty(),
        Value::String(s) => s.trim().is_empty(),
        _ => false,
    }
}

pub(super) fn validate(schema: &Value, fields: &Value) -> Result<()> {
    let data = fields
        .as_object()
        .ok_or_else(|| Fault::invalid("缺少厂商表单内容"))?;
    let props = schema["properties"]
        .as_object()
        .ok_or_else(|| Fault::invalid("厂商表单缺少属性"))?;
    if let Some(required) = schema["required"].as_array() {
        for key in required.iter().filter_map(Value::as_str) {
            if data.get(key).is_none_or(blank) {
                return Err(Fault::invalid(format!("请填写 {key}")));
            }
        }
    }
    if !props.is_empty() && data.values().all(blank) {
        return Err(Fault::invalid("请选择或填写答复，也可以点「不回答」。"));
    }
    for (name, v) in data {
        if !props.get(name).is_some_and(|spec| accepts(spec, v)) {
            return Err(Fault::invalid(format!("请检查 {name} 的类型、范围和选项")));
        }
    }
    Ok(())
}

impl Edit<'_> {
    pub(super) fn answer_form(
        &mut self,
        letter: &Letter,
        answer: &Answer,
    ) -> Result<Option<Value>> {
        let id = &letter.task;
        if letter.source == INTERRUPTED {
            if id == ORCHESTRATOR {
                let idea = self
                    .board
                    .ideas
                    .values_mut()
                    .find(|i| i.interrupted_form == letter.id)
                    .ok_or_else(|| Fault::conflict("原消息已不存在"))?;
                idea.error.clear();
                idea.done = false;
                self.board.reception.queue.push(idea.id.clone());
            } else {
                if self.task(id)?.status == Status::Blocked {
                    self.move_to(id, Action::Wake)?;
                }
                let text = restored_form_message(letter, answer);
                self.queue_input(id, self.message("system", text, answer.files.clone()))?;
            }
            return Ok(None);
        }
        if *self.form(id)? != letter.id {
            return Err(Fault::conflict("厂商提问已经失效"));
        }
        if id != ORCHESTRATOR {
            let mut fields = format!("厂商提问「{}」的原答复：{}", letter.title, answer.action);
            if answer.action == "accept" {
                fields.push_str(&answer.fields.to_string());
            }
            let original = self.message("system", fields, answer.files.clone());
            // 仍持有厂商回合，按答复时间与其他续跑请求一起等名额。
            let now = self.now;
            let t = self.change(id)?;
            t.queued_at = now;
            t.unconfirmed.push(original);
        }
        Ok(Some(form_response(answer)))
    }

    pub(super) fn interrupt_form(&mut self, id: &str) -> Result<Option<Id>> {
        let key = std::mem::take(self.form(id)?);
        if let Some(l) = self.board.letters.get_mut(&key)
            && l.task == id
            && l.kind == Kind::Form
            && l.state == LetterState::Pending
        {
            l.source = INTERRUPTED.into();
            return Ok(Some(key));
        }
        Ok(None)
    }

    /// 同一会话重发未答原题时只恢复投递通道，不再生成第二封信。
    pub fn ask_form(&mut self, id: &str, body: Value) -> Result<()> {
        if !self.form(id)?.is_empty() {
            return Err(Fault::conflict("该会话已有待答复表单"));
        }
        let original = self.board.ideas.get(&self.board.reception.current);
        let prior = self.board.letters.values_mut().find(|l| {
            l.task == id
                && l.kind == Kind::Form
                && l.state == LetterState::Pending
                && l.source == INTERRUPTED
                && l.body == body
                && (id != ORCHESTRATOR || original.is_some_and(|i| i.interrupted_form == l.id))
        });
        let key = if let Some(l) = prior {
            l.source = "runtime".into();
            l.id.clone()
        } else {
            let title = body["message"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("厂商提问")
                .chars()
                .take(MAX_SUBJECT)
                .collect();
            self.insert_letter(id, Kind::Form, title, body, vec![], "runtime")
        };
        *self.form(id)? = key;
        Ok(())
    }

    pub fn form(&mut self, id: &str) -> Result<&mut Id> {
        if id == ORCHESTRATOR {
            Ok(&mut self.board.reception.form)
        } else {
            Ok(&mut self.change(id)?.form)
        }
    }

    pub fn close_form(&mut self, id: &str) -> Result<()> {
        let key = std::mem::take(self.form(id)?);
        if let Some(l) = self.board.letters.get_mut(&key)
            && l.state == LetterState::Pending
        {
            l.state = LetterState::Withdrawn
        }
        Ok(())
    }
}
