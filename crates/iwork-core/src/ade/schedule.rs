use super::*;
use serde_json::json;
use std::collections::BTreeSet;

/// 子任务合入须等上级回合释放工作区。显式说明等待条件，避免占住最后一个并发名额。
pub const CHILDREN_PENDING: &str = "如无其他独立工作，请立即结束本轮，不要休眠或轮询。结束本轮后 iWork 才能合入子任务，届时自动汇总结果并唤醒你。";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Work {
    Run(Id),
    Check(Id),
    Land(Id),
    ResumeForm(Id),
    Stop(Id),
    Dependency(Id, Id),
}

pub fn has_children(board: &Board, id: &str) -> bool {
    board
        .tasks
        .values()
        .any(|t| t.parent == id && !t.status.ended())
}

pub fn independent(board: &Board, t: &Task) -> bool {
    t.parent.is_empty()
        || board
            .tasks
            .get(&t.parent)
            .is_none_or(|p| p.project != t.project)
}

/// 每轮只发出一项，宿主占用名额或提交状态后再选，避免同时合入同一分支。
pub fn next_work(board: &Board, running: &BTreeSet<Id>) -> Option<Work> {
    let mut candidates = vec![];
    let mut checking = BTreeSet::new();
    let mut landing = BTreeSet::new();
    for id in running {
        if let Some(t) = board.tasks.get(id) {
            if t.status == Status::Validating && !independent(board, t) {
                checking.insert(&t.parent);
            }
            if t.merging {
                landing.insert(&t.project);
            }
        }
    }
    for t in board.tasks.values().filter(|t| !running.contains(&t.id)) {
        if t.status == Status::Cancelling {
            return Some(Work::Stop(t.id.clone()));
        }
        if t.status == Status::Queued
            && let Some(dep) = t.prerequisites.iter().find(|id| {
                board
                    .tasks
                    .get(*id)
                    .is_some_and(|d| matches!(d.status, Status::Failed | Status::Cancelled))
            })
        {
            return Some(Work::Dependency(t.id.clone(), dep.clone()));
        }
        if running.len() >= usize::from(board.settings.parallel) {
            continue;
        }
        let w = if t.merging && !landing.contains(&t.project) {
            Work::Land(t.id.clone())
        } else {
            match t.status {
                Status::Active if !t.form.is_empty() => {
                    if board
                        .letters
                        .get(&t.form)
                        .is_some_and(|l| l.state == LetterState::Answered)
                    {
                        Work::ResumeForm(t.id.clone())
                    } else {
                        continue;
                    }
                }
                Status::Queued
                    if t.prerequisites.iter().all(|id| {
                        board
                            .tasks
                            .get(id)
                            .is_some_and(|d| d.status == Status::Completed)
                    }) && !checking.contains(&t.id) =>
                {
                    Work::Run(t.id.clone())
                }
                Status::Active if t.attempt.is_empty() && !checking.contains(&t.id) => {
                    Work::Run(t.id.clone())
                }
                Status::Validating
                    if independent(board, t)
                        || !running.contains(&t.parent)
                            && !checking.contains(&t.parent)
                            && board
                                .tasks
                                .get(&t.parent)
                                .is_none_or(|p| p.status != Status::Active) =>
                {
                    Work::Check(t.id.clone())
                }
                _ => continue,
            }
        };
        candidates.push((
            !t.priority && t.status == Status::Queued,
            t.queued_at,
            t.id.as_str(),
            w,
        ))
    }
    candidates
        .into_iter()
        .min_by_key(|(new, at, id, _)| (*new, *at, *id))
        .map(|(_, _, _, w)| w)
}

pub fn input_text(messages: &[Message]) -> String {
    messages
        .iter()
        .map(|m| match m.role.as_str() {
            "system" => format!("[iWork 系统消息]\n{}", m.text),
            _ => m.text.clone(),
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

impl Edit<'_> {
    pub fn block_dependency(&mut self, id: &str, dep: &str) -> Result<()> {
        let text = format!("前置任务「{}」失败或已取消。", self.task(dep)?.title);
        self.confirm(
            id,
            "忽略未完成的前置任务？",
            &text,
            "同意后继续，不同意将取消此任务。",
            &format!("prerequisite:{dep}"),
        )
    }
    pub fn start(&mut self, id: &str) -> Result<Id> {
        let t = self.task(id)?;
        if t.status == Status::Queued {
            if !t.prerequisites.iter().all(|d| {
                self.task(d)
                    .is_ok_and(|dep| dep.status == Status::Completed)
            }) {
                return Err(Fault::conflict("前置任务尚未完成"));
            }
            self.move_to(id, Action::Start)?;
        } else if t.status != Status::Active || !t.attempt.is_empty() {
            return Err(Fault::conflict("任务已在执行或不可启动"));
        }
        let attempt = (self.id)();
        let t = self.change(id)?;
        t.attempt = attempt.clone();
        t.inflight.append(&mut t.pending);
        Ok(attempt)
    }

    pub fn end_turn(&mut self, id: &str) -> Result<()> {
        if self.task(id)?.status != Status::Active {
            return Err(Fault::conflict("没有正在执行的回合"));
        }
        let t = self.change(id)?;
        t.inflight.clear();
        t.failures = 0;
        t.attempt.clear();
        if !t.pending.is_empty() {
            if !t.delivery.is_empty() {
                self.finish_delivery(id, "superseded")?;
                self.change(id)?.delivery.clear()
            }
            return Ok(());
        }
        if !t.delivery.is_empty() {
            return self.move_to(id, Action::Submit);
        }
        if pending(self.board, id) {
            return self.move_to(id, Action::WaitReply);
        }
        if has_children(self.board, id) {
            return self.move_to(id, Action::WaitChildren);
        }
        if !self.task(id)?.reminded {
            self.change(id)?.reminded = true;
            self.system(
                id,
                "尚未收到交付。做完请调用 iwork_submit_result，需要拍板请调用 iwork_send_letter。",
            )
        } else {
            self.confirm(
                id,
                "任务没有交付，继续执行吗？",
                "已经提醒过一次，仍未收到成果或来信。",
                "同意后继续，不同意则取消任务。",
                "empty",
            )
        }
    }

    pub fn run_error(&mut self, id: &str, message: String) -> Result<()> {
        self.record(id, self.message("error", &message, vec![]));
        let t = self.change(id)?;
        t.error = message;
        t.attempt.clear();
        t.failures += 1;
        if t.failures > RETRIES {
            self.move_to(id, Action::Fail)?;
            self.wake_parent(id)?;
        }
        Ok(())
    }

    pub fn wake_parent(&mut self, id: &str) -> Result<()> {
        let parent = self.task(id)?.parent.clone();
        if parent.is_empty()
            || self.task(&parent)?.status.ended()
            || self.task(&parent)?.status == Status::Cancelling
        {
            return Ok(());
        }
        let children: Vec<_> = self
            .board
            .tasks
            .values()
            .filter(|t| t.parent == parent)
            .collect();
        let awaken = children.iter().all(|t| t.status.ended())
            || children.iter().any(|t| {
                matches!(t.status, Status::Failed | Status::Cancelled) && !t.delivered_to_parent
            });
        if !awaken {
            return Ok(());
        }
        let mut notes = vec![];
        let mut ready = vec![];
        for t in children
            .into_iter()
            .filter(|c| c.status.ended() && !c.delivered_to_parent)
        {
            let details = if let Some(d) = self.board.deliveries.get(&t.delivery) {
                format!(
                    "结论：{}\n改动：{}\n遗留：{}",
                    d.conclusion, d.changes, d.remaining
                )
            } else {
                t.error.clone()
            };
            notes.push(format!(
                "「{}」({}) {:?}\n{details}",
                t.title, t.id, t.status
            ));
            ready.push(t.id.clone());
        }
        if ready.is_empty() {
            return Ok(());
        }
        for id in ready {
            self.change(&id)?.delivered_to_parent = true;
        }
        if self.task(&parent)?.status == Status::Blocked {
            self.move_to(&parent, Action::Wake)?
        }
        self.system(&parent, format!("子任务结果\n{}", notes.join("\n\n")))
    }

    pub fn stopped(&mut self, id: &str) -> Result<()> {
        self.move_to(id, Action::Stopped)?;
        let t = self.change(id)?;
        t.pending.clear();
        t.inflight.clear();
        t.merging = false;
        t.form.clear();
        self.wake_parent(id)
    }

    /// 恢复不重新发出效果未明的输入，也不把已处理的信改回待答复。
    pub fn recover(&mut self) -> Result<()> {
        for id in self.board.tasks.keys().cloned().collect::<Vec<_>>() {
            let t = self.task(&id)?;
            if t.status == Status::Active {
                if !t.form.is_empty()
                    && let Some(l) = self.board.letters.get_mut(&t.form.clone())
                    && l.state == LetterState::Pending
                {
                    l.state = LetterState::Withdrawn;
                }
                let current = self.change(&id)?;
                current.form.clear();
                current.inflight.clear();
                self.resume_letter(
                    &id,
                    "后台意外退出。工作区和已保存的执行记录仍在，继续时会先核对已有进度。",
                )?;
            }
        }
        if !self.board.reception.current.is_empty() {
            let id = std::mem::take(&mut self.board.reception.current);
            if let Some(idea) = self.board.ideas.get_mut(&id) {
                idea.done = true;
                if idea.task.is_empty() && idea.candidates.is_empty() {
                    idea.error = "上次分派中断，请检查任务树后重试。".into()
                }
            }
        }
        Ok(())
    }
    pub fn resume_letter(&mut self, id: &str, text: &str) -> Result<()> {
        self.insert_letter(
            id,
            Kind::Resume,
            "继续上次中断的任务？".into(),
            json!({"text":text}),
            vec![],
            "resume",
        );
        self.move_to(id, Action::WaitReply)
    }
}
