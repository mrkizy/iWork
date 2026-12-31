//! 厂商问题保留原类型。只校验 ACP 表单支持的基础类型和候选约束，不能用字符串替代结构化答复。
use super::*;
use std::collections::BTreeSet;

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
