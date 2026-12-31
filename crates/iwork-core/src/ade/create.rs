use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    pub title: String,
    pub goal: String,
    pub write_code: bool,
    #[serde(default)]
    pub project: Id,
    #[serde(default)]
    pub background: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub vendor: Id,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub effort: String,
    #[serde(default)]
    pub prerequisites: Vec<Id>,
}

pub struct Origin<'a> {
    pub parent: &'a str,
    pub creator: &'a str,
    pub original: Option<&'a Message>,
}

fn pick(options: &[&str]) -> String {
    options
        .iter()
        .find(|v| !v.is_empty())
        .copied()
        .unwrap_or_default()
        .to_owned()
}

pub fn descendants(board: &Board, id: &str) -> Vec<Id> {
    let mut found = vec![id.to_owned()];
    let mut pos = 0;
    while pos < found.len() {
        let parent = &found[pos];
        let children = board
            .tasks
            .values()
            .filter(|t| t.parent == *parent)
            .map(|t| t.id.clone())
            .collect::<Vec<_>>();
        found.extend(children);
        pos += 1;
    }
    found
}

pub fn check_prerequisites(board: &Board, id: &str, prerequisites: &[Id]) -> Result<()> {
    let t = task(board, id)?;
    let mut visited = BTreeSet::new();
    let mut stack: Vec<_> = prerequisites.iter().map(String::as_str).collect();
    while let Some(next) = stack.pop() {
        if !visited.insert(next) {
            continue;
        }
        if next == id {
            return Err(Fault::invalid("前置任务不能成环"));
        }
        let dependency = task(board, next)?;
        if dependency.root != t.root {
            return Err(Fault::invalid("前置任务必须属于同一棵任务树"));
        }
        stack.extend(dependency.prerequisites.iter().map(String::as_str));
    }
    Ok(())
}

impl Edit<'_> {
    /// 先验证所有条目和依赖再写入，可由调用方在创建第一项前做一次父工作区检查点。
    pub fn plan(&self, origin: Origin<'_>, drafts: Vec<Draft>) -> Result<Vec<Task>> {
        if !(1..=MAX_BATCH).contains(&drafts.len()) {
            return Err(Fault::invalid(format!("一次须创建 1–{MAX_BATCH} 个任务")));
        }
        let parent = if origin.parent.is_empty() {
            None
        } else {
            Some(self.task(origin.parent)?)
        };
        if let Some(p) = parent {
            if p.depth >= MAX_DEPTH {
                return Err(Fault::invalid(format!("任务最多 {MAX_DEPTH} 层")));
            }
            if !matches!(p.status, Status::Active | Status::Queued | Status::Blocked)
                || !p.delivery.is_empty()
            {
                return Err(Fault::conflict("该任务不能派生子任务"));
            }
        }
        let mut tasks = Vec::with_capacity(drafts.len());
        for d in drafts {
            ensure_title(&d.title, "title", MAX_TITLE)?;
            if d.goal.trim().is_empty() {
                return Err(Fault::invalid("缺少必填字段 goal"));
            }
            if parent.is_some() && d.reason.trim().is_empty() {
                return Err(Fault::invalid("缺少必填字段 reason"));
            }
            let project = pick(&[&d.project, parent.map_or("", |p| p.project.as_str())]);
            let p = self
                .board
                .projects
                .get(&project)
                .filter(|p| !p.removed)
                .ok_or_else(|| Fault::missing("请先添加项目"))?;
            if p.missing {
                return Err(Fault::unavailable("项目目录找不到，请重新定位"));
            }
            let vendor = pick(&[
                &d.vendor,
                parent.map_or("", |t| t.vendor.as_str()),
                &p.vendor,
                &self.board.settings.vendor,
            ]);
            ensure_provider(self.board, &vendor)?;
            let same = p.vendor.is_empty() || p.vendor == vendor;
            let id = (self.id)();
            let root = parent.map_or_else(|| id.clone(), |t| t.root.clone());
            for dep in &d.prerequisites {
                let previous = self.task(dep)?;
                if previous.root != root {
                    return Err(Fault::invalid("前置任务必须属于同一棵任务树"));
                }
                if dep == origin.parent
                    || descendants(self.board, dep)
                        .iter()
                        .any(|v| v == origin.parent)
                {
                    return Err(Fault::invalid("不能等待自己的上级任务"));
                }
                check_prerequisites(self.board, dep, &previous.prerequisites)?;
            }
            let original = origin.original.map(|m| m.text.clone()).unwrap_or_default();
            if origin.original.is_some() && original.trim().is_empty() {
                return Err(Fault::invalid("用户原话不能为空"));
            }
            tasks.push(Task {
                conversation: id.clone(),
                id,
                root,
                parent: origin.parent.into(),
                project,
                depth: parent.map_or(1, |t| t.depth + 1),
                title: d.title,
                goal: d.goal,
                reason: d.reason,
                original,
                background: d.background,
                write_code: d.write_code,
                prerequisites: d.prerequisites,
                vendor,
                model: pick(&[&d.model, if same { &p.model } else { "" }]),
                effort: pick(&[&d.effort, if same { &p.effort } else { "" }]),
                creator: origin.creator.into(),
                created: self.now,
                queued_at: self.now,
                files: origin.original.map(|m| m.files.clone()).unwrap_or_default(),
                ..Task::default()
            });
        }
        Ok(tasks)
    }

    pub fn create(&mut self, tasks: Vec<Task>) -> Result<Vec<Id>> {
        let mut ids = vec![];
        for t in tasks {
            let id = t.id.clone();
            if self.board.tasks.contains_key(&id) {
                return Err(Fault::conflict("任务编号冲突"));
            }
            let text = format!(
                "目标\n{}\n\n用户原话\n{}\n\n补充背景\n{}",
                t.goal, t.original, t.background
            );
            let msg = self.message("user", text, t.files.clone());
            if let Some(p) = self.board.projects.get_mut(&t.project) {
                p.last_active = self.now
            }
            self.board.tasks.insert(id.clone(), t);
            self.queue_input(&id, msg)?;
            ids.push(id);
        }
        Ok(ids)
    }

    pub fn cancel(&mut self, id: &str) -> Result<Vec<Id>> {
        if self.task(id)?.status.ended() {
            return Err(Fault::conflict("任务已经结束"));
        }
        let mut stopped = vec![];
        for child in descendants(self.board, id) {
            if !self.task(&child)?.status.ended() {
                if self.task(&child)?.status != Status::Cancelling {
                    self.move_to(&child, Action::Cancel)?
                }
                stopped.push(child)
            }
        }
        Ok(stopped)
    }

    pub fn retry(&mut self, id: &str) -> Result<()> {
        let task = self.task(id)?;
        if task.status != Status::Failed {
            return Err(Fault::conflict("只有出错任务可以重试"));
        }
        if !task.parent.is_empty() && self.task(&task.parent)?.status.ended() {
            return Err(Fault::conflict("父任务已结束，请基于它新建任务"));
        }
        self.move_to(id, Action::Wake)?;
        self.system(id, "用户要求重试，请核对已有改动再继续。")
    }

    pub fn interject(&mut self, id: &str, input: Message) -> Result<()> {
        if input.text.trim().is_empty() && input.files.is_empty() {
            return Err(Fault::invalid("插话内容不能为空"));
        }
        let t = self.task(id)?;
        if t.merging || !t.form.is_empty() {
            return Err(Fault::conflict("请先完成当前合入或厂商提问"));
        }
        match t.status {
            Status::Queued | Status::Active => {}
            Status::Failed => self.retry(id)?,
            Status::Blocked => self.move_to(id, Action::Wake)?,
            Status::ReviewReady => {
                self.withdraw_pending(id);
                self.finish_delivery(id, "returned")?;
                self.move_to(id, Action::Wake)?;
            }
            Status::Validating => {}
            _ => return Err(Fault::conflict("任务已结束，请基于它新建任务")),
        }
        self.queue_input(id, input)
    }
}
