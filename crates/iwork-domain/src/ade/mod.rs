//! 任务、信件与交付的持久化模型。外部系统只在端口实现中解析自己的标识。
mod fault;
pub use fault::*;
mod letter;
mod task;
pub use letter::*;
pub use task::*;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_DEPTH: u8 = 5;
pub const MAX_BATCH: usize = 50;
pub const MAX_TITLE: usize = 60;
pub const MAX_SUBJECT: usize = 80;
pub const MAX_CONTEXT: usize = 200;
pub const MAX_PROMPT: usize = 500;
pub const MAX_PARALLEL: u8 = 16;
pub const DEFAULT_PARALLEL: u8 = 4;
pub const MAX_ATTACHMENT: u64 = 20 * 1024 * 1024;
pub const RETRIES: u8 = 2;
pub const CHECK_FAILURES: u8 = 3;
pub const CHECK_SECONDS: u64 = 30 * 60;
pub const ORCHESTRATOR: &str = "orchestrator";
pub const DEFAULT_PROMPT: &str =
    "你正在 iWork 的一个任务里工作，用户不一定在线。需要用户决定时，用 iwork_send_letter 来信。
一封信只谈一件事，写到不看执行记录也能决定；有多个独立问题时发议题信。进度不用来信。
发信后若还有不受影响的工作可以继续，否则结束本轮，答复会自动送回。
需要单独跟踪或验收的工作，可用 iwork_spawn_tasks 开成子任务。
做完后用 iwork_submit_result 交付，并写明怎么验证。合入目标分支由 iWork 在用户验收后完成。";

pub type Id = String;
pub type Map<T> = BTreeMap<Id, T>;
pub type Time = i64;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub parallel: u8,
    pub vendor: Id,
    pub prompt: String,
    pub shortcut: String,
    pub autostart: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            parallel: DEFAULT_PARALLEL,
            vendor: Id::new(),
            prompt: DEFAULT_PROMPT.into(),
            shortcut: "CommandOrControl+Shift+Space".into(),
            autostart: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogStatus {
    #[default]
    Ready,
    Loading,
    Empty,
    Failed,
}

impl CatalogStatus {
    fn ready(&self) -> bool {
        *self == Self::Ready
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provider {
    pub id: Id,
    pub name: String,
    pub version: String,
    pub available: bool,
    pub reason: String,
    pub models: Vec<String>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub model_names: Map<String>,
    #[serde(default, skip_serializing_if = "CatalogStatus::ready")]
    pub catalog_status: CatalogStatus,
    pub model: String,
    pub efforts: Vec<String>,
    pub quota: String,
    pub images: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub image_support_known: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: Id,
    pub name: String,
    pub path: String,
    pub identity: String,
    pub pinned: bool,
    pub removed: bool,
    pub missing: bool,
    pub last_active: Time,
    pub vendor: Id,
    /// 跟随全局设置时，保留选定模型或思考强度时的厂商。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model_vendor: Id,
    pub model: String,
    pub effort: String,
    pub checks: Vec<String>,
}

impl Project {
    pub fn defaults_vendor<'a>(&'a self, global: &'a str) -> &'a str {
        if !self.vendor.is_empty() {
            &self.vendor
        } else if !self.model_vendor.is_empty() {
            &self.model_vendor
        } else {
            global
        }
    }

    pub fn remember_defaults_vendor(&mut self, global: &str) {
        if !self.vendor.is_empty() || (self.model.is_empty() && self.effort.is_empty()) {
            self.model_vendor.clear();
        } else if self.model_vendor.is_empty() {
            self.model_vendor = global.to_owned();
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRef {
    pub id: Id,
    pub name: String,
    pub mime: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub id: Id,
    pub role: String,
    pub text: String,
    pub files: Vec<FileRef>,
    pub at: Time,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub task: Id,
    pub message: Message,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    pub title: String,
    pub project: Id,
    pub location: String,
    pub reason: String,
    pub goal: String,
    pub background: String,
    pub write_code: bool,
    pub vendor: Id,
    pub parent: Id,
    pub existing: Id,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Idea {
    pub id: Id,
    /// 入队时的分派厂商。旧记录留空，在出队时读取全局默认。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub vendor: Id,
    /// 用户指定时才覆盖新任务原有的继承规则。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub vendor_selected: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub actual_model: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub images_by_path: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub interrupted_form: Id,
    pub original: Message,
    pub reply: String,
    pub candidates: Vec<Placement>,
    pub receipt: Option<Placement>,
    pub task: Id,
    pub dispatched: bool,
    pub done: bool,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reception {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub form: Id,
    pub session: Id,
    pub vendor: Id,
    pub current: Id,
    pub queue: Vec<Id>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Archive {
    pub id: Id,
    pub title: String,
    pub at: Time,
}

/// 只保留索引与尚未消费的输入，长时间线按需从存储加载。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Board {
    pub settings: Settings,
    pub providers: Map<Provider>,
    pub projects: Map<Project>,
    pub tasks: Map<Task>,
    pub letters: Map<Letter>,
    pub deliveries: Map<Delivery>,
    pub ideas: Map<Idea>,
    pub reception: Reception,
    pub archives: Map<Archive>,
}
