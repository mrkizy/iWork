use super::{FileRef, Id, Time};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Choice,
    Confirm,
    Topics,
    Review,
    Notice,
    Resume,
    Form,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LetterState {
    Pending,
    Answered,
    Withdrawn,
    Unread,
    Read,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Letter {
    pub id: Id,
    pub task: Id,
    pub kind: Kind,
    pub title: String,
    pub body: Value,
    pub files: Vec<FileRef>,
    pub state: LetterState,
    pub created: Time,
    pub read_at: Option<Time>,
    pub answer: Option<Answer>,
    pub answered_at: Option<Time>,
    pub source: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Answer {
    pub action: String,
    pub text: String,
    pub selected: Vec<usize>,
    pub fields: Value,
    pub files: Vec<FileRef>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Topic {
    pub title: String,
    pub goal: String,
    pub background: String,
    pub write_code: bool,
}
