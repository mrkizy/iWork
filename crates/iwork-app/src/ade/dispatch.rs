use super::*;
use std::collections::BTreeSet;

pub(super) fn summary(t: &Task) -> Value {
    json!({"id":t.id,"project":t.project,"parent":t.parent,"title":t.title,
           "status":t.status,"goal":t.goal.chars().take(MAX_CONTEXT).collect::<String>()})
}

fn projects(b: &Board) -> Vec<Value> {
    let mut all = b
        .projects
        .values()
        .filter(|p| !p.removed && !p.missing)
        .collect::<Vec<_>>();
    all.sort_by_key(|p| std::cmp::Reverse((p.pinned, p.last_active)));
    all.into_iter()
        .map(|p| json!({"id":p.id,"name":p.name}))
        .collect()
}

pub fn index(b: &Board, filters: &Value) -> Vec<Value> {
    let project = optional(filters, "project");
    let status = optional(filters, "status");
    let keyword = optional(filters, "keyword").to_lowercase();
    let awaiting: BTreeSet<_> = b
        .letters
        .values()
        .filter(|l| l.state == LetterState::Pending)
        .map(|l| &l.task)
        .collect();
    b.tasks
        .values()
        .filter(|t| {
            b.projects.get(&t.project).is_some_and(|p| !p.removed)
                && (project.is_empty() || t.project == project)
        })
        .filter_map(|t| {
            let mut entry = summary(t);
            let pending = awaiting.contains(&t.id);
            let resume_queued = t.status == Status::Active
                && !t.form.is_empty()
                && b.letters
                    .get(&t.form)
                    .is_some_and(|l| l.state == LetterState::Answered);
            let original = !resume_queued && entry["status"] == status;
            // 只细分索引中的状态，绝不把信件或用户答复交给跨项目会话。
            match t.status {
                Status::Active if resume_queued => entry["status"] = "queued".into(),
                Status::Active if pending && !t.form.is_empty() => {
                    entry["status"] = "waiting_reply".into()
                }
                Status::Active if pending => entry["status"] = "active_pending".into(),
                Status::Blocked if pending => entry["status"] = "waiting_reply".into(),
                Status::Blocked if t.wait == Some(Wait::Children) => {
                    entry["status"] = "waiting_children".into()
                }
                _ => {}
            }
            let matched = match status {
                "" => true,
                "waiting_reply" => pending,
                _ => original || entry["status"] == status,
            };
            matched.then_some(entry)
        })
        .filter(|v| {
            keyword.is_empty()
                || ["id", "title", "goal"]
                    .iter()
                    .any(|k| optional(v, k).to_lowercase().contains(&keyword))
        })
        .collect()
}

pub fn orchestrator_input(b: &Board, idea: &Idea) -> String {
    let available = b
        .providers
        .values()
        .filter(|p| p.available)
        .map(|p| json!({"id":p.id,"name":p.name}))
        .collect::<Vec<_>>();
    let mut input = format!(
        "message_id: {}\n可用项目：{}\n可用厂商：{}\n用户原话：\n{}",
        idea.id,
        json!(projects(b)),
        json!(available),
        idea.original.text
    );
    if let Some(letter) = b.letters.get(&idea.interrupted_form)
        && let Some(answer) = &letter.answer
    {
        input.push_str("\n\n[iWork 系统消息]\n");
        input.push_str(&restored_form_message(letter, answer));
    }
    input
}

fn placement(t: &Task, reason: String, existing: bool) -> Placement {
    let location = if existing {
        "追加到已有任务"
    } else if t.parent.is_empty() {
        "新任务"
    } else {
        "子任务"
    };
    Placement {
        title: t.title.clone(),
        project: t.project.clone(),
        location: location.into(),
        reason,
        goal: t.goal.clone(),
        background: t.background.clone(),
        write_code: t.write_code,
        vendor: t.vendor.clone(),
        parent: t.parent.clone(),
        existing: if existing {
            t.id.clone()
        } else {
            String::new()
        },
    }
}

/// 首次分派和预览候选遵循同一选择。改归属时沿用原任务现值。
fn idea_draft(idea: &Idea, arg: Value) -> Result<Draft> {
    let mut draft: Draft = serde_json::from_value(arg)?;
    if idea.vendor_selected && idea.task.is_empty() {
        if !draft.vendor.is_empty() && draft.vendor != idea.vendor {
            draft.effort.clear();
            draft.model.clear();
        }
        draft.vendor.clone_from(&idea.vendor);
        if !idea.model.is_empty() {
            draft.model.clone_from(&idea.model);
        }
    }
    Ok(draft)
}

impl<W: Workspaces> Application<'_, '_, W> {
    pub(super) fn idea(&mut self, arg: &Value, files: Vec<FileRef>) -> Result<Value> {
        let original = self.edit.message("user", required(arg, "text")?, files);
        let id = original.id.clone();
        let vendor = optional(arg, "vendor");
        let model = optional(arg, "model");
        let b = &mut self.edit.board;
        let mut idea = Idea {
            id: id.clone(),
            original,
            vendor: if vendor.is_empty() {
                b.settings.vendor.clone()
            } else {
                vendor.into()
            },
            vendor_selected: !vendor.is_empty() || !model.is_empty(),
            model: model.into(),
            ..Default::default()
        };
        if projects(b).is_empty() {
            idea.reply = "还没有可用项目。请先添加项目，再告诉我想做什么。".into();
            idea.done = true;
        } else {
            ensure_provider(b, &idea.vendor)?;
            let info = &b.providers[&idea.vendor];
            if !model.is_empty() && !info.models.contains(&idea.model) {
                return Err(Fault::unavailable("该模型已不在厂商列表中，请重新选择"));
            }
            b.reception.queue.push(id.clone());
        }
        b.ideas.insert(id.clone(), idea);
        Ok(json!({"message_id":id}))
    }

    fn locate(&mut self, idea: &Idea, mut arg: Value) -> Result<Value> {
        let reason = required(&arg, "reason")?.to_owned();
        let existing = optional(&arg, "existing").to_owned();
        let (id, mut receipt) = if !existing.is_empty() {
            let t = self.edit.task(&existing)?;
            let mut p = placement(t, reason, true);
            p.background = optional(&arg, "background").into();
            self.edit.interject(&existing, idea.original.clone())?;
            if !p.background.trim().is_empty() {
                self.edit
                    .system(&existing, format!("补充背景\n{}", p.background))?;
            }
            (existing, p)
        } else {
            let parent = take(&mut arg, "parent");
            take(&mut arg, "existing");
            take(&mut arg, "location");
            take(&mut arg, "message_id");
            required(&arg, "project")?;
            let draft = idea_draft(idea, arg)?;
            let ids = self.add_tasks(
                parent.as_str().unwrap_or_default(),
                ORCHESTRATOR,
                Some(&idea.original),
                vec![draft],
            )?;
            let task = self.edit.task(&ids[0])?;
            (ids[0].clone(), placement(task, reason, false))
        };
        if self.edit.task(&id)?.workspace.dirty_source {
            receipt.reason.push_str("（未带入工作副本的未提交改动）");
        }
        let row = self
            .edit
            .board
            .ideas
            .get_mut(&idea.id)
            .ok_or_else(|| Fault::missing("找不到原始消息"))?;
        row.receipt = Some(receipt.clone());
        row.task = id.clone();
        row.candidates.clear();
        row.dispatched = true;
        Ok(json!({"task":id,"receipt":receipt}))
    }

    pub(super) fn select_placement(&mut self, id: &str, n: usize) -> Result<Value> {
        let idea = self
            .edit
            .board
            .ideas
            .get(id)
            .cloned()
            .ok_or_else(|| Fault::missing("找不到归属候选"))?;
        let p = idea
            .candidates
            .get(n)
            .ok_or_else(|| Fault::conflict("候选不存在或已选择"))?;
        self.locate(&idea, json!(p))
    }

    pub(super) fn reassign(&mut self, id: &str, arg: &Value) -> Result<Value> {
        let original = self
            .edit
            .board
            .ideas
            .get(id)
            .cloned()
            .ok_or_else(|| Fault::missing("找不到分派记录"))?;
        let old = self.edit.task(&original.task)?.clone();
        if old.status.ended() || old.status == Status::Cancelling || old.merging {
            return Err(Fault::conflict("原任务不可改归属"));
        }
        let parent = optional(arg, "parent");
        if !parent.is_empty()
            && descendants(self.edit.board, &old.id)
                .iter()
                .any(|s| s == parent)
        {
            return Err(Fault::invalid("新位置不能在将取消的任务中"));
        }
        let draft = json!({"title":old.title,"goal":old.goal,"background":original.receipt.as_ref().map_or("",|r|&r.background),
            "project":required(arg,"project")?,"parent":parent,"vendor":old.vendor,"model":old.model,
            "effort":old.effort,"write_code":old.write_code,"reason":"用户更改归属"});
        let result = self.locate(&original, draft)?;
        let new = required(&result, "task")?.to_owned();
        self.edit.cancel(&old.id)?;
        self.edit.change(&old.id)?.linked = new.clone();
        self.edit.change(&new)?.linked = old.id;
        Ok(result)
    }

    pub(super) fn dispatch(&mut self, name: &str, mut args: Value) -> Result<Value> {
        match name {
            "iwork_list_projects" => return Ok(json!({"projects":projects(self.edit.board)})),
            "iwork_search_tasks" => return Ok(json!({"tasks":index(self.edit.board,&args)})),
            _ => {}
        }
        let id = required(&args, "message_id")?.to_owned();
        if self.edit.board.reception.current != id {
            return Err(Fault::invalid("必须使用当前消息的 message_id"));
        }
        let idea = self
            .edit
            .board
            .ideas
            .get(&id)
            .cloned()
            .ok_or_else(|| Fault::missing("找不到原始消息"))?;
        if idea.dispatched {
            return Err(Fault::conflict("此消息已处理"));
        }
        let response = match name {
            "iwork_create_task" => {
                if args.get("existing").is_some() {
                    return Err(Fault::invalid("创建任务不能指定 existing"));
                }
                return self.locate(&idea, args);
            }
            "iwork_append_to_task" => {
                args["existing"] = json!(required(&args, "task")?);
                return self.locate(&idea, args);
            }
            "iwork_ask_placement" => {
                let candidates = args["candidates"]
                    .as_array()
                    .filter(|c| (2..=3).contains(&c.len()))
                    .ok_or_else(|| Fault::invalid("请提供 2–3 个候选"))?;
                let mut choices = Vec::with_capacity(candidates.len());
                for c in candidates {
                    let mut v = c.clone();
                    let existing = take(&mut v, "existing");
                    let parent = take(&mut v, "parent");
                    let reason = required(c, "reason")?.to_owned();
                    let project = required(c, "project")?;
                    let draft = idea_draft(&idea, v)?;
                    let mut p =
                        if let Some(existing) = existing.as_str().filter(|id| !id.is_empty()) {
                            let t = self.edit.task(existing)?;
                            if t.project != project
                                || matches!(
                                    t.status,
                                    Status::Completed | Status::Cancelled | Status::Cancelling
                                )
                            {
                                return Err(Fault::invalid("候选无法追加到该项目的指定任务"));
                            }
                            let mut p = placement(t, reason, true);
                            p.background = draft.background;
                            p
                        } else {
                            let plan = self.edit.plan(
                                Origin {
                                    parent: parent.as_str().unwrap_or_default(),
                                    creator: ORCHESTRATOR,
                                    original: Some(&idea.original),
                                },
                                vec![draft],
                            )?;
                            placement(&plan[0], reason, false)
                        };
                    if !p.existing.is_empty() {
                        p.parent.clear();
                    }
                    if choices.contains(&p) {
                        return Err(Fault::invalid("候选不能重复"));
                    }
                    choices.push(p);
                }
                self.edit.board.ideas.get_mut(&id).unwrap().candidates = choices;
                json!({"waiting_for_selection":true})
            }
            "iwork_cancel_task" | "iwork_retry_task" => {
                let task = required(&args, "task")?;
                let cancel = name == "iwork_cancel_task";
                if !intent::requested(self.edit.board, task, &idea.original.text, cancel) {
                    return Err(Fault::invalid("用户未明确要求该操作"));
                }
                if cancel {
                    self.edit.cancel(task)?;
                } else {
                    self.edit.retry(task)?;
                }
                json!({"task":task,"accepted":true})
            }
            _ => return Err(Fault::invalid("未知分派工具")),
        };
        self.edit.board.ideas.get_mut(&id).unwrap().dispatched = true;
        Ok(response)
    }
}
