//! 任务规则。在一次命令的候选投影上运行，失败时调用者整体丢弃该候选。
mod create;
mod form;
mod letters;
mod recovery;
mod schedule;
mod validation;
pub use create::*;
pub use form::{form_response, restored_form_message};
pub use letters::*;
pub use recovery::turn_input;
pub use schedule::*;
pub use validation::*;

use iwork_domain::ade::*;
use serde_json::Value;

pub struct Edit<'a> {
    pub board: &'a mut Board,
    pub now: Time,
    pub id: fn() -> Id,
    pub records: Vec<Record>,
}

pub fn task<'a>(board: &'a Board, id: &str) -> Result<&'a Task> {
    board
        .tasks
        .get(id)
        .ok_or_else(|| Fault::missing(format!("找不到任务 {id}")))
}

pub fn ensure_title(text: &str, field: &str, limit: usize) -> Result<()> {
    if text.trim().is_empty() || text.chars().count() > limit {
        return Err(Fault::invalid(format!("{field} 必填，长度为 1–{limit} 字")));
    }
    Ok(())
}

pub fn required<'a>(v: &'a Value, field: &str) -> Result<&'a str> {
    v.get(field)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| Fault::invalid(format!("缺少必填字段 {field}")))
}

pub fn ensure_provider(board: &Board, id: &str) -> Result<()> {
    match board.providers.get(id) {
        Some(p) if p.available => Ok(()),
        Some(p) => Err(Fault::unavailable(format!(
            "{} 不可用，{}",
            p.name, p.reason
        ))),
        None => Err(Fault::unavailable(format!("未检测到厂商 {id}"))),
    }
}

impl<'a> Edit<'a> {
    pub fn new(board: &'a mut Board, now: Time, id: fn() -> Id) -> Self {
        Self {
            board,
            now,
            id,
            records: vec![],
        }
    }
    pub fn task(&self, id: &str) -> Result<&Task> {
        task(self.board, id)
    }
    pub fn change(&mut self, id: &str) -> Result<&mut Task> {
        self.board
            .tasks
            .get_mut(id)
            .ok_or_else(|| Fault::missing(format!("找不到任务 {id}")))
    }
    pub fn message(&self, role: &str, text: impl Into<String>, files: Vec<FileRef>) -> Message {
        Message {
            id: (self.id)(),
            role: role.into(),
            text: text.into(),
            files,
            at: self.now,
        }
    }
    pub fn record(&mut self, id: &str, message: Message) {
        self.records.push(Record {
            task: id.into(),
            message,
        })
    }
    pub fn queue_input(&mut self, id: &str, message: Message) -> Result<()> {
        self.change(id)?.pending.push(message.clone());
        self.record(id, message);
        Ok(())
    }
    pub fn system(&mut self, id: &str, text: impl Into<String>) -> Result<()> {
        self.queue_input(id, self.message("system", text, vec![]))
    }
    pub fn move_to(&mut self, id: &str, action: Action) -> Result<()> {
        let now = self.now;
        let t = self.change(id)?;
        let (status, wait) = transition(t.status, action).ok_or_else(|| {
            Fault::conflict(format!(
                "任务 {id} 处在 {:?}，不能执行 {action:?}",
                t.status
            ))
        })?;
        t.status = status;
        t.wait = wait;
        if status == Status::Cancelling {
            t.validation = None;
        }
        t.ended = status.ended().then_some(now);
        if status == Status::Queued {
            t.priority = true;
            t.queued_at = now;
            t.error.clear();
            t.failures = 0;
            t.delivered_to_parent = false;
            t.reminded = false;
            t.delivery.clear();
        }
        if status != Status::Active {
            t.attempt.clear();
        }
        if matches!(
            status,
            Status::Failed | Status::Cancelling | Status::Cancelled
        ) {
            self.withdraw_pending(id);
        } else if status == Status::Queued {
            for letter in self.board.letters.values_mut().filter(|l| {
                l.task == id && l.kind == Kind::Resume && l.state == LetterState::Pending
            }) {
                letter.state = LetterState::Withdrawn;
            }
        }
        Ok(())
    }
    pub fn settings(&mut self, s: Settings) -> Result<()> {
        if !(1..=MAX_PARALLEL).contains(&s.parallel) {
            return Err(Fault::invalid(format!(
                "并发上限须在 1–{MAX_PARALLEL} 之间"
            )));
        }
        if s.prompt.chars().count() > MAX_PROMPT {
            return Err(Fault::invalid(format!(
                "追加提示词不能超过 {MAX_PROMPT} 字"
            )));
        }
        if self.board.settings.vendor != s.vendor {
            ensure_provider(self.board, &s.vendor)?;
            // 旧项目可能没有记录当初选模型时的厂商。先按更换前的设置补齐。
            for p in self.board.projects.values_mut() {
                p.remember_defaults_vendor(&self.board.settings.vendor);
            }
        }
        self.board.settings = s;
        Ok(())
    }
}
