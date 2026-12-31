//! 系统效果只响应已提交的设置和信件事件。
use super::*;
use iwork_client_core::ade::LIMIT;
use iwork_proto::pb;
use std::collections::BTreeSet;
use std::sync::Mutex;
use tauri_plugin_global_shortcut::Shortcut;

pub async fn import(client: &Desktop, paths: Vec<PathBuf>) -> Result<Vec<Value>> {
    let mut files = vec![];
    for path in paths {
        let meta = tokio::fs::metadata(&path).await.map_err(fault)?;
        if !meta.is_file() {
            return Err(fault("请选择普通文件"));
        }
        if meta.len() > LIMIT as u64 {
            return Err(fault("单个附件不能超过 20 MB"));
        }
        let bytes = tokio::fs::read(&path).await.map_err(fault)?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| fault("文件名不是 UTF-8"))?;
        files.push(client.upload(name, bytes).await?);
    }
    Ok(files)
}

pub fn warn(app: &tauri::AppHandle, text: &str) {
    if let Err(e) = app.emit_to(MAIN, "native-error", text) {
        tracing::warn!(%e,"could not deliver diagnostic")
    }
}

pub fn validate_shortcut(app: &tauri::AppHandle, value: &str) -> Result<()> {
    if value.is_empty() {
        return Ok(());
    }
    let key = value
        .parse::<Shortcut>()
        .map_err(|_| fault("快捷键格式无效"))?;
    let shortcuts = app.global_shortcut();
    if !shortcuts.is_registered(key) {
        shortcuts
            .register(key)
            .map_err(|_| fault("无法注册快捷键，请换一个组合"))?;
        shortcuts.unregister(key).map_err(fault)?;
    }
    Ok(())
}

#[derive(Default)]
struct State {
    pending: BTreeSet<String>,
    shortcut: String,
}

#[derive(Default)]
pub struct Effects(Mutex<State>);

impl Effects {
    pub fn apply(
        &self,
        app: &tauri::AppHandle,
        patch: &pb::AdeViewPatch,
    ) -> std::result::Result<(), String> {
        if patch.snapshot_json.is_empty()
            && !patch
                .changes
                .iter()
                .any(|c| matches!(c.collection.as_str(), "letters" | "settings"))
        {
            return Ok(());
        }
        let mut state = self.0.lock().map_err(|_| "系统提示更新失败".to_string())?;
        let mut shortcut = None;
        let old = state.pending.len();
        if !patch.snapshot_json.is_empty() {
            let v: Value =
                serde_json::from_slice(&patch.snapshot_json).map_err(|e| e.to_string())?;
            state.pending.clear();
            if let Some(rows) = v["letters"].as_object() {
                for (id, l) in rows {
                    if l["state"] == "pending" {
                        state.pending.insert(id.clone());
                    }
                }
            }
            shortcut = v["settings"]["shortcut"].as_str().map(str::to_string);
        }
        for c in &patch.changes {
            if c.collection == "letters" {
                let pending = !c.removed
                    && serde_json::from_slice::<Value>(&c.value_json).map_err(|e| e.to_string())?["state"]
                        == "pending";
                if pending {
                    state.pending.insert(c.id.clone());
                } else {
                    state.pending.remove(&c.id);
                }
            }
            if c.collection == "settings" {
                shortcut = serde_json::from_slice::<Value>(&c.value_json)
                    .map_err(|e| e.to_string())?["shortcut"]
                    .as_str()
                    .map(str::to_string);
            }
        }
        let count = state.pending.len();
        if count != old || !patch.snapshot_json.is_empty() {
            app.run_on_main_thread(move || {
                let label = (count > 0).then(|| count.to_string());
                dock::set_badge(label.as_deref());
                if count > old {
                    dock::request_attention()
                }
            })
            .map_err(|e| e.to_string())?;
        }
        if let Some(next) = shortcut
            && next != state.shortcut
        {
            let keys = app.global_shortcut();
            if !next.is_empty() {
                keys.register(next.as_str())
                    .map_err(|e| format!("无法注册全局快捷键，{e}"))?;
            }
            if !state.shortcut.is_empty() {
                keys.unregister(state.shortcut.as_str())
                    .map_err(|e| e.to_string())?;
            }
            state.shortcut = next;
        }
        Ok(())
    }
}
