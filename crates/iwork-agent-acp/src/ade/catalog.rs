//! 只从会话配置中取可选值。名称用于展示，绝不拿名称推断调用标识。
use iwork_ports::ade::{ModelChoice, Signal};
use serde_json::Value;
use std::collections::HashSet;

fn option<'a>(options: &'a Value, id: &str) -> Option<&'a Value> {
    options.as_array()?.iter().find(|o| o["configId"] == id)
}

pub(super) fn selection<'a>(options: &'a Value, id: &str) -> Option<&'a str> {
    option(options, id)?["currentValue"].as_str()
}

fn items(options: &Value, id: &str) -> Option<Vec<ModelChoice>> {
    let list = option(options, id)?["options"].as_array()?;
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for group in list {
        let members = group["options"]
            .as_array()
            .map_or(std::slice::from_ref(group), Vec::as_slice);
        for item in members {
            let Some(value) = item["value"].as_str() else {
                continue;
            };
            if value.trim().is_empty() || !seen.insert(value) {
                continue;
            }
            result.push(ModelChoice {
                id: value.into(),
                name: item["name"].as_str().unwrap_or_default().trim().into(),
            });
        }
    }
    Some(result)
}

pub(super) fn models(options: &Value) -> Option<Vec<ModelChoice>> {
    items(options, "model")
}

pub(super) fn choices(options: &Value, id: &str) -> Vec<String> {
    items(options, id)
        .unwrap_or_default()
        .into_iter()
        .map(|m| m.id)
        .collect()
}

pub(super) fn changed(options: &Value) -> Option<Signal> {
    let current = selection(options, "model").map(String::from);
    let models = models(options);
    (current.is_some() || models.is_some()).then_some(Signal::Model { current, models })
}

#[cfg(test)]
mod tests {
    use super::super::updates::Updates;
    use super::*;
    use iwork_domain::ade::Result;
    use iwork_ports::ade::Channel;
    use serde_json::json;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Catalog(Mutex<Vec<Signal>>);

    impl Channel for Catalog {
        async fn signal(&self, signal: Signal) -> Result<Value> {
            self.0.lock().unwrap().push(signal);
            Ok(Value::Null)
        }
        async fn cancelled(&self) {
            std::future::pending().await
        }
    }

    #[tokio::test]
    async fn a3_v4_only_live_root_updates_change_choices_and_missing_is_not_empty() {
        let channel = Catalog::default();
        let updates = Updates::default();
        let event = |session: &str, item: Value| {
            json!({
                "sessionId": session, "update": {
                    "sessionUpdate": "config_option_update", "configOptions": [item],
                }
            })
        };
        let item = json!({"configId":"model","currentValue":"a","options":[
            {"value":"a","name":"Version A"},{"value":"a","name":"duplicate"},
            {"value":"b","name":" "},{"value":"C","name":"C"}
        ]});
        updates
            .notice("session/update", &event("main", item.clone()), &channel)
            .await
            .unwrap();
        updates.begin("main");
        for (source, value) in [
            ("child", item.clone()),
            (
                "main",
                json!({"configId":"other","currentValue":"???","options":[]}),
            ),
            ("main", item),
            ("main", json!({"configId":"model","currentValue":"b"})),
            ("main", json!({"configId":"model","options":[]})),
        ] {
            updates
                .notice("session/update", &event(source, value), &channel)
                .await
                .unwrap();
        }
        let signals = channel.0.into_inner().unwrap();
        let [
            Signal::Model {
                current: Some(a),
                models: Some(options),
            },
            Signal::Model {
                current: Some(b),
                models: None,
            },
            Signal::Model {
                current: None,
                models: Some(withdrawn),
            },
        ] = &signals[..]
        else {
            panic!("{signals:?}")
        };
        assert_eq!((a.as_str(), b.as_str()), ("a", "b"));
        assert_eq!(
            options
                .iter()
                .map(|m| (m.id.as_str(), m.name.as_str()))
                .collect::<Vec<_>>(),
            [("a", "Version A"), ("b", ""), ("C", "C")]
        );
        assert!(withdrawn.is_empty());
    }

    #[test]
    fn a3_models_preserve_group_order_and_case_without_duplicate_or_empty_entries() {
        let options = serde_json::json!([
            {"configId":"other","options":[{"value":"ignored"}]},
            {"configId":"model","options":[
                {"name":"甲","options":[{"value":"new/X"},{"value":""},{"value":"new/x"}]},
                {"name":"乙","options":[{"value":"new/X"},{"value":" "},{"value":"next:7"}]}
            ]}
        ]);
        assert_eq!(choices(&options, "model"), ["new/X", "new/x", "next:7"]);
        assert!(choices(&options, "missing").is_empty());
    }
}
