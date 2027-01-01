use super::{FileRef, Id, Message, Time};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Queued,
    Active,
    Blocked,
    Validating,
    ReviewReady,
    Failed,
    Cancelling,
    Cancelled,
    Completed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wait {
    Reply,
    Children,
}

/// 未设置时尚未派发检查。合入前的提交与检查证据保存在对应的交付中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Validation {
    Running,
    Integrating,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Start,
    WaitReply,
    WaitChildren,
    Submit,
    Fail,
    Wake,
    Rework,
    Ready,
    Complete,
    Cancel,
    Stopped,
}

/// 表外转换返回 None。等待原因和状态同时计算，避免遗留上一次的等待标志。
pub fn transition(status: Status, action: Action) -> Option<(Status, Option<Wait>)> {
    use Action::*;
    use Status::*;
    let state = match (status, action) {
        (Queued, Start) => Active,
        (Active | Queued | Validating, WaitReply) => return Some((Blocked, Some(Wait::Reply))),
        (Active, WaitChildren) => return Some((Blocked, Some(Wait::Children))),
        (Active, Submit) => Validating,
        (Active, Fail) => Failed,
        (Blocked | Failed | ReviewReady, Wake) | (Validating, Rework) => Queued,
        (Validating, Ready) => ReviewReady,
        (ReviewReady | Validating, Complete) => Completed,
        (Queued | Active | Blocked | Validating | ReviewReady, Cancel) => Cancelling,
        (Cancelling, Stopped) => Cancelled,
        _ => return None,
    };
    Some((state, None))
}

impl Task {
    pub fn has_branch(&self) -> bool {
        self.write_code || !self.workspace.collection.is_empty()
    }
    pub fn branch_dir(&self) -> &str {
        if self.workspace.collection.is_empty() {
            &self.workspace.path
        } else {
            &self.workspace.collection
        }
    }
}

impl Status {
    pub fn ended(self) -> bool {
        matches!(self, Self::Failed | Self::Cancelled | Self::Completed)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    /// 只做分析的任务保持原工作目录，按需另设收取代码的目录。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub collection: String,
    pub path: String,
    pub branch: String,
    pub base: String,
    pub target: String,
    pub dirty_source: bool,
    pub merged: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    pub cached: u64,
    pub total: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: Id,
    pub project: Id,
    pub root: Id,
    pub parent: Id,
    pub depth: u8,
    pub title: String,
    pub goal: String,
    pub original: String,
    pub background: String,
    pub reason: String,
    pub write_code: bool,
    pub prerequisites: Vec<Id>,
    pub vendor: Id,
    pub model: String,
    pub effort: String,
    pub actual_model: String,
    pub workspace: Workspace,
    pub conversation: Id,
    pub session: Id,
    pub status: Status,
    pub wait: Option<Wait>,
    pub creator: String,
    pub created: Time,
    /// 仅首个 ADE 回合写入。排队优先级不代表任务已经运行过。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<Time>,
    pub ended: Option<Time>,
    pub queued_at: Time,
    pub priority: bool,
    pub failures: u8,
    pub check_failures: u8,
    pub reminded: bool,
    pub error: String,
    pub usage: Usage,
    pub pending: Vec<Message>,
    pub inflight: Vec<Message>,
    /// 上次尝试中送达结果未确定的内容，只在恢复时作为历史资料核对。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unconfirmed: Vec<Message>,
    pub delivery: Id,
    pub delivered_to_parent: bool,
    pub files: Vec<FileRef>,
    pub linked: Id,
    pub migrated: bool,
    pub form: Id,
    pub merging: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub validation: Option<Validation>,
    pub attempt: Id,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Delivery {
    pub id: Id,
    pub task: Id,
    pub number: u32,
    pub conclusion: String,
    pub revision: String,
    pub changes: String,
    pub checks: String,
    pub verify: String,
    pub remaining: String,
    pub outcome: String,
    pub created: Time,
    pub files: Vec<FileRef>,
    pub diff: Option<FileRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_log: Option<FileRef>,
}
