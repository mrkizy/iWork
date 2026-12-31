use super::*;
use serde_json::json;
use std::collections::BTreeSet;

pub fn pending(board: &Board, id: &str) -> bool {
    board
        .letters
        .values()
        .any(|l| l.task == id && l.state == LetterState::Pending)
}

fn items<'a>(body: &'a Value, field: &str, max: usize) -> Result<&'a [Value]> {
    body[field]
        .as_array()
        .filter(|v| (2..=max).contains(&v.len()))
        .map(Vec::as_slice)
        .ok_or_else(|| Fault::invalid(format!("字段 {field} 需要 2–{max} 项")))
}

pub fn validate_letter(kind: Kind, body: &Value) -> Result<()> {
    match kind {
        Kind::Choice | Kind::Confirm => {
            for field in ["situation", "impact"] {
                required(body, field)?;
            }
            if kind == Kind::Choice {
                for o in items(body, "options", 5)? {
                    for k in ["name", "effect", "cost"] {
                        required(o, k)?;
                    }
                }
                let recommendation = required(body, "recommendation")?;
                if !items(body, "options", 5)?
                    .iter()
                    .any(|o| o["name"] == recommendation)
                {
                    return Err(Fault::invalid("recommendation 必须是 options 里的名称"));
                }
                required(body, "rationale")?;
            } else {
                required(body, "question")?;
            }
        }
        Kind::Topics => {
            required(body, "description")?;
            for t in items(body, "topics", MAX_BATCH)? {
                let item: Topic = serde_json::from_value(t.clone())?;
                ensure_title(&item.title, "topics.title", MAX_TITLE)?;
                required(t, "goal")?;
                if !t["background"].is_string() {
                    return Err(Fault::invalid("缺少必填字段 topics.background"));
                }
            }
        }
        Kind::Notice => {
            required(body, "text")?;
        }
        _ => return Err(Fault::invalid("该类型只能由系统生成")),
    }
    Ok(())
}

pub fn validate_answer(letter: &Letter, answer: &Answer, code: bool) -> Result<()> {
    if letter.state != LetterState::Pending {
        return Err(Fault::conflict("来信已处理或撤回"));
    }
    let comment = !answer.text.trim().is_empty();
    let action = answer.action.as_str();
    let selected = &answer.selected;
    let valid = match letter.kind {
        Kind::Choice => {
            action.is_empty()
                && match selected.as_slice() {
                    [] => comment,
                    [n] => *n < items(&letter.body, "options", 5)?.len(),
                    _ => false,
                }
        }
        Kind::Confirm => matches!(action, "yes" | "no") || action.is_empty() && comment,
        Kind::Topics => {
            let count = items(&letter.body, "topics", MAX_BATCH)?.len();
            action.is_empty()
                && (comment || !selected.is_empty())
                && selected.iter().all(|i| *i < count)
                && selected.iter().collect::<BTreeSet<_>>().len() == selected.len()
        }
        Kind::Review => {
            action == "accept" || action == "merge" && code || action == "return" && comment
        }
        Kind::Resume => matches!(action, "continue" | "abandon"),
        Kind::Form => match action {
            "decline" => true,
            "accept" => {
                form::validate(&letter.body["requestedSchema"], &answer.fields)?;
                true
            }
            _ => false,
        },
        Kind::Notice => false,
    };
    if valid {
        Ok(())
    } else {
        Err(Fault::invalid("请给出有效答复，退回时必须填写意见"))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Effects {
    pub spawned: Vec<Id>,
    pub cancel: Vec<Id>,
    pub merge: bool,
    pub form: Option<Value>,
}

impl Edit<'_> {
    pub fn send(&mut self, task: &str, body: Value, files: Vec<FileRef>) -> Result<Id> {
        if self.task(task)?.status != Status::Active || !self.task(task)?.delivery.is_empty() {
            return Err(Fault::conflict("只有正在执行且未交付的任务能来信"));
        }
        let kind: Kind = serde_json::from_value(
            body.get("kind")
                .cloned()
                .ok_or_else(|| Fault::invalid("缺少必填字段 kind"))?,
        )?;
        let title = required(&body, "title")?.to_owned();
        ensure_title(&title, "title", MAX_SUBJECT)?;
        validate_letter(kind, &body)?;
        Ok(self.insert_letter(task, kind, title, body, files, "agent"))
    }

    pub fn insert_letter(
        &mut self,
        task: &str,
        kind: Kind,
        title: String,
        body: Value,
        files: Vec<FileRef>,
        source: &str,
    ) -> Id {
        let id = (self.id)();
        let state = if kind == Kind::Notice {
            LetterState::Unread
        } else {
            LetterState::Pending
        };
        let letter = Letter {
            id: id.clone(),
            task: task.into(),
            kind,
            title,
            body,
            files,
            state,
            created: self.now,
            read_at: None,
            answered_at: None,
            answer: None,
            source: source.into(),
        };
        self.board.letters.insert(id.clone(), letter);
        id
    }
    pub fn confirm(
        &mut self,
        id: &str,
        title: &str,
        reason: &str,
        question: &str,
        source: &str,
    ) -> Result<()> {
        let body =
            json!({"situation":reason,"question":question,"impact":"任务会在这里等待你的决定。"});
        self.insert_letter(id, Kind::Confirm, title.into(), body, vec![], source);
        self.move_to(id, Action::WaitReply)
    }
    pub fn withdraw(&mut self, id: &str, letter: &str) -> Result<()> {
        let l = self
            .board
            .letters
            .get_mut(letter)
            .filter(|l| l.task == id && l.source == "agent")
            .ok_or_else(|| Fault::missing("找不到当前任务发出的信"))?;
        if l.state != LetterState::Pending {
            return Err(Fault::conflict("只能撤回待答复的来信"));
        }
        l.state = LetterState::Withdrawn;
        Ok(())
    }
    pub fn withdraw_pending(&mut self, id: &str) {
        for letter in self
            .board
            .letters
            .values_mut()
            .filter(|l| l.task == id && l.state == LetterState::Pending)
        {
            letter.state = LetterState::Withdrawn;
        }
    }
    pub fn read(&mut self, id: &str) -> Result<()> {
        let l = self
            .board
            .letters
            .get_mut(id)
            .ok_or_else(|| Fault::missing("找不到这封信"))?;
        if l.kind != Kind::Notice {
            return Err(Fault::invalid("只有通知可标为已读"));
        }
        l.state = LetterState::Read;
        l.read_at.get_or_insert(self.now);
        Ok(())
    }

    pub fn topic_tasks(&self, letter: &Letter, a: &Answer) -> Result<Vec<Task>> {
        let mut drafts = vec![];
        for i in &a.selected {
            let topic: Topic = serde_json::from_value(letter.body["topics"][i].clone())?;
            drafts.push(Draft {
                title: topic.title,
                goal: topic.goal,
                background: topic.background,
                reason: format!("由议题「{}」派生", letter.title),
                write_code: topic.write_code,
                ..Default::default()
            })
        }
        self.plan(
            Origin {
                parent: &letter.task,
                creator: "user",
                original: None,
            },
            drafts,
        )
    }

    pub fn reply(&mut self, letter_id: &str, answer: Answer) -> Result<Effects> {
        let letter = self
            .board
            .letters
            .get(letter_id)
            .ok_or_else(|| Fault::missing("找不到这封信"))?
            .clone();
        let id = &letter.task;
        let code = if letter.kind == Kind::Form {
            if self.form(id)? != letter_id {
                return Err(Fault::conflict("厂商提问已经失效"));
            }
            false
        } else {
            self.task(id)?.write_code
        };
        validate_answer(&letter, &answer, code)?;
        let mut effects = Effects::default();
        if letter.kind == Kind::Topics && !answer.selected.is_empty() {
            let tasks = self.topic_tasks(&letter, &answer)?;
            effects.spawned = self.create(tasks)?;
        }
        let current = self.board.letters.get_mut(letter_id).expect("已校验信件");
        current.state = LetterState::Answered;
        current.answer = Some(answer.clone());
        current.read_at.get_or_insert(self.now);
        current.answered_at = Some(self.now);

        if letter.kind == Kind::Form {
            if id != ORCHESTRATOR {
                let mut fields = format!("厂商提问「{}」的原答复：{}", letter.title, answer.action);
                if answer.action == "accept" {
                    fields.push_str(&answer.fields.to_string());
                }
                let original = self.message("system", fields, answer.files.clone());
                // 仍持有厂商回合，按答复时间与其他续跑请求一起等名额。
                let now = self.now;
                let t = self.change(id)?;
                t.queued_at = now;
                t.unconfirmed.push(original);
            }
            effects.form = Some(if answer.action == "decline" {
                json!({"action":"decline"})
            } else {
                json!({"action":"accept","content":answer.fields})
            });
            return Ok(effects);
        }
        if letter.kind == Kind::Review {
            match answer.action.as_str() {
                "accept" => {
                    self.finish_delivery(id, "accepted")?;
                    self.move_to(id, Action::Complete)?;
                    self.wake_parent(id)?;
                    return Ok(effects);
                }
                "merge" => {
                    self.change(id)?.merging = true;
                    effects.merge = true;
                    return Ok(effects);
                }
                _ => self.finish_delivery(id, "returned")?,
            }
        }
        if answer.action == "abandon" || answer.action == "no" && letter.source != "agent" {
            effects.cancel = self.cancel(id)?;
            return Ok(effects);
        }
        if let Some(bad) = letter.source.strip_prefix("prerequisite:") {
            self.change(id)?.prerequisites.retain(|d| d != bad);
        }
        if letter.source == "check" {
            self.change(id)?.check_failures = 0
        }
        let choice = answer
            .selected
            .iter()
            .map(|i| {
                if letter.kind == Kind::Choice {
                    letter.body["options"][i]["name"]
                        .as_str()
                        .unwrap_or_default()
                } else {
                    letter.body["topics"][i]["title"]
                        .as_str()
                        .unwrap_or_default()
                }
            })
            .collect::<Vec<_>>()
            .join("、");
        let decision = match answer.action.as_str() {
            "yes" => "同意",
            "no" => "不同意",
            "return" => "退回",
            "continue" => "继续",
            _ => "",
        };
        let mut text = format!(
            "对「{}」的答复：{}{} {}",
            letter.title, decision, choice, answer.text
        );
        if letter.kind == Kind::Resume {
            text.push_str(
                "\n先核对原会话、工作区和本任务信件，确认已做过哪些操作，只继续未完成的部分。",
            );
        }
        if !effects.spawned.is_empty() {
            text.push_str(&format!(
                "\n已建立子任务：{}\n{CHILDREN_PENDING}",
                effects.spawned.join("、")
            ))
        }
        if matches!(self.task(id)?.status, Status::Blocked | Status::ReviewReady) {
            self.move_to(id, Action::Wake)?
        }
        self.queue_input(id, self.message("system", text, answer.files))?;
        Ok(effects)
    }
}
