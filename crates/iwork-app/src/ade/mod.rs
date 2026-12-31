//! 应用层按来源分离用户命令、任务协作和总入口分派。身份来自发起连接，不取自参数。
mod dispatch;
mod intent;
pub mod project;
pub mod tools;
pub use dispatch::{index, orchestrator_input};

use iwork_core::ade::*;
use iwork_domain::ade::*;
use iwork_ports::ade::Workspaces;
use serde_json::{Value, json};
use std::path::Path;

pub struct Application<'a, 'b, W: Workspaces> {
    pub edit: &'a mut Edit<'b>,
    pub spaces: &'a W,
}

pub fn optional<'a>(arg: &'a Value, key: &str) -> &'a str {
    arg[key].as_str().unwrap_or_default()
}

pub fn count_to_cancel(b: &Board, id: &str) -> usize {
    descendants(b, id)
        .iter()
        .filter(|t| b.tasks.get(*t).is_some_and(|t| !t.status.ended()))
        .count()
}

fn take(arg: &mut Value, key: &str) -> Value {
    arg.as_object_mut()
        .and_then(|m| m.remove(key))
        .unwrap_or_default()
}

impl<W: Workspaces> Application<'_, '_, W> {
    /// 为代码任务逐层准备同项目父分支，在这里才确定子任务的起点。
    pub fn prepare_workspace(&mut self, id: &str) -> Result<Workspace> {
        let t = self.edit.task(id)?.clone();
        if t.write_code {
            self.prepare_ancestors(&t)?;
        }
        let parent = self.edit.board.tasks.get(&t.parent);
        let project = &self.edit.board.projects[&t.project];
        self.spaces.prepare(Path::new(&project.path), &t, parent)
    }

    fn prepare_ancestors(&mut self, task: &Task) -> Result<()> {
        let Some(parent) = self
            .edit
            .board
            .tasks
            .get(&task.parent)
            .filter(|p| p.project == task.project && p.workspace.branch.is_empty())
            .cloned()
        else {
            return Ok(());
        };
        if parent.depth >= task.depth {
            return Err(Fault::conflict("上级任务的层级不正确"));
        }
        self.prepare_ancestors(&parent)?;
        let upstream = self.edit.board.tasks.get(&parent.parent);
        let repo = Path::new(&self.edit.board.projects[&parent.project].path);
        let workspace = if parent.write_code {
            self.spaces.prepare(repo, &parent, upstream)?
        } else {
            self.spaces.collect(repo, &parent, upstream)?
        };
        self.edit.change(&parent.id)?.workspace = workspace;
        Ok(())
    }

    fn add_tasks(
        &mut self,
        parent: &str,
        creator: &str,
        original: Option<&Message>,
        drafts: Vec<Draft>,
    ) -> Result<Vec<Id>> {
        let mut tasks = self.edit.plan(
            Origin {
                parent,
                creator,
                original,
            },
            drafts,
        )?;
        for t in &mut tasks {
            if t.write_code && independent(self.edit.board, t) {
                let project = &self.edit.board.projects[&t.project];
                t.workspace = self.spaces.capture(Path::new(&project.path))?;
            }
        }
        if !parent.is_empty() {
            let task = self.edit.task(parent)?;
            if task.write_code && !task.workspace.path.is_empty() {
                self.spaces.checkpoint(task)?;
            }
        }
        self.edit.create(tasks)
    }

    pub fn user(&mut self, op: &str, mut arg: Value, files: Vec<FileRef>) -> Result<Value> {
        let id = optional(&arg, "id").to_owned();
        match op {
            "settings" => self.edit.settings(serde_json::from_value(arg)?)?,
            "submit_idea" => return self.idea(required(&arg, "text")?, files),
            "select_placement" => {
                return self.select_placement(
                    &id,
                    arg["index"]
                        .as_u64()
                        .ok_or_else(|| Fault::invalid("缺少候选序号"))?
                        as usize,
                );
            }
            "reassign" => return self.reassign(&id, &arg),
            "create_task" => {
                let parent = take(&mut arg, "parent");
                let draft = serde_json::from_value(arg)?;
                let ids = self.add_tasks(
                    parent.as_str().unwrap_or_default(),
                    "user",
                    None,
                    vec![draft],
                )?;
                return Ok(json!({"ids":ids}));
            }
            "interrupt" => {
                let message = self.edit.message("user", optional(&arg, "text"), files);
                self.edit.interject(&id, message)?;
            }
            "cancel_task" => {
                self.edit.cancel(&id)?;
            }
            "retry_task" => self.edit.retry(&id)?,
            "set_model" => {
                let existing = self.edit.task(&id)?;
                let vendor = optional(&arg, "vendor");
                if !vendor.is_empty() && vendor != existing.vendor {
                    if !matches!(existing.status, Status::Queued | Status::Blocked)
                        || !existing.session.is_empty()
                        || existing.started.is_some()
                        || existing.failures > 0
                    {
                        return Err(Fault::conflict("开始执行后不能更换厂商"));
                    }
                    ensure_provider(self.edit.board, vendor)?;
                    self.edit.change(&id)?.vendor = vendor.into();
                }
                let t = self.edit.change(&id)?;
                if t.status.ended() && t.status != Status::Failed {
                    return Err(Fault::conflict("已结束任务不可更改模型"));
                }
                t.model = optional(&arg, "model").into();
                t.effort = optional(&arg, "effort").into();
            }
            "read_letter" => self.edit.read(&id)?,
            "reply" => {
                let mut answer: Answer = serde_json::from_value(arg["answer"].clone())?;
                answer.files = files;
                let letter = self
                    .edit
                    .board
                    .letters
                    .get(&id)
                    .ok_or_else(|| Fault::missing("找不到信件"))?;
                if letter.kind == Kind::Topics && !answer.selected.is_empty() {
                    validate_answer(letter, &answer, self.edit.task(&letter.task)?.write_code)?;
                    self.edit.topic_tasks(letter, &answer)?;
                    let parent = self.edit.task(&letter.task)?;
                    if parent.write_code && !parent.workspace.path.is_empty() {
                        self.spaces.checkpoint(parent)?;
                    }
                }
                self.edit.reply(&id, answer)?;
            }
            "merge_later" => {
                let t = self.edit.task(&id)?;
                if t.status != Status::Completed
                    || !t.has_branch()
                    || t.workspace.merged
                    || t.merging
                    || t.delivery.is_empty()
                    || !independent(self.edit.board, t)
                {
                    return Err(Fault::conflict("此任务当前不可合入"));
                }
                self.edit.change(&id)?.merging = true;
            }
            "delete_history" => self.delete(&id)?,
            "pin_project" | "remove_project" | "project_settings" => {
                self.update_project(&id, op, &arg)?
            }
            _ => return Err(Fault::unavailable(format!("命令 {op} 已停用或不可用"))),
        }
        Ok(Value::Null)
    }
    fn delete(&mut self, id: &str) -> Result<()> {
        self.edit.task(id)?;
        let children = descendants(self.edit.board, id);
        if children.iter().any(|c| {
            self.edit
                .board
                .tasks
                .get(c)
                .is_some_and(|t| !t.status.ended() || t.merging)
        }) {
            return Err(Fault::conflict("请先结束任务及其子任务"));
        }
        let b = &mut self.edit.board;
        if b.tasks.values().any(|t| {
            !children.contains(&t.id)
                && !t.status.ended()
                && t.prerequisites.iter().any(|d| children.contains(d))
        }) {
            return Err(Fault::conflict("仍有任务需要这些前置任务"));
        }
        for key in &children {
            b.tasks.remove(key);
        }
        b.letters.retain(|_, l| !children.contains(&l.task));
        b.deliveries.retain(|_, d| !children.contains(&d.task));
        b.ideas.retain(|_, i| !children.contains(&i.task));
        Ok(())
    }

    pub fn tool(
        &mut self,
        caller: &str,
        name: &str,
        mut args: Value,
        files: Vec<FileRef>,
    ) -> Result<Value> {
        let dispatch = caller == ORCHESTRATOR;
        if !tools::allowed(dispatch, name) {
            return Err(Fault::invalid("当前会话不能使用该工具"));
        }
        if dispatch {
            return self.dispatch(name, args);
        }
        if args.get("task").is_some()
            || args.get("task_id").is_some()
            || args.get("caller").is_some()
        {
            return Err(Fault::invalid("工具的任务身份由会话绑定"));
        }
        let t = self.edit.task(caller)?;
        if t.status != Status::Active {
            return Err(Fault::conflict("任务已停止"));
        }
        take(&mut args, "files");
        match name {
            "iwork_send_letter" => Ok(json!({"letter":self.edit.send(caller,args,files)?})),
            "iwork_withdraw_letter" => {
                self.edit.withdraw(caller, required(&args, "letter")?)?;
                Ok(json!({"withdrawn":true}))
            }
            "iwork_spawn_tasks" => {
                let drafts = serde_json::from_value(take(&mut args, "tasks"))?;
                let tasks = self.add_tasks(caller, "agent", None, drafts)?;
                Ok(json!({"tasks":tasks,"next_step":CHILDREN_PENDING}))
            }
            "iwork_submit_result" => Ok(json!({"delivery":self.edit.submit(caller,&args,files)?})),
            "iwork_get_task" => {
                let id = optional(&args, "child");
                let target = if id.is_empty() {
                    t
                } else {
                    let child = self.edit.task(id)?;
                    if child.parent != caller {
                        return Err(Fault::invalid("只可查看直接子任务"));
                    }
                    child
                };
                let b = &self.edit.board;
                let letters = b
                    .letters
                    .values()
                    .filter(|l| l.task == target.id)
                    .collect::<Vec<_>>();
                let children = b
                    .tasks
                    .values()
                    .filter(|t| t.parent == target.id)
                    .map(dispatch::summary)
                    .collect::<Vec<_>>();
                let mut result =
                    json!({"task":dispatch::summary(target),"letters":letters,"children":children});
                if has_children(b, caller) {
                    result["next_step"] = CHILDREN_PENDING.into();
                }
                Ok(result)
            }
            _ => Err(Fault::invalid("未知协作工具")),
        }
    }
}
