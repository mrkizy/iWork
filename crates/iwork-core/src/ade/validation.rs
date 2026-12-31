use super::*;
use serde_json::json;

#[derive(Clone, Debug, Default)]
pub struct Evidence {
    pub changes: String,
    pub revision: String,
    pub checks: String,
    pub diff: Option<FileRef>,
}

impl Edit<'_> {
    pub fn submit(&mut self, id: &str, data: &Value, files: Vec<FileRef>) -> Result<Id> {
        let t = self.task(id)?;
        if t.status != Status::Active || !t.delivery.is_empty() {
            return Err(Fault::conflict("任务未在执行或已经交付"));
        }
        if has_children(self.board, id) {
            return Err(Fault::conflict(format!(
                "仍有未结束的子任务。{CHILDREN_PENDING}"
            )));
        }
        if pending(self.board, id) {
            return Err(Fault::conflict("仍有待答复的信，答复后会自动唤醒。"));
        }
        let number = self
            .board
            .deliveries
            .values()
            .filter(|d| d.task == id)
            .count() as u32
            + 1;
        let d = Delivery {
            id: (self.id)(),
            number,
            task: id.into(),
            created: self.now,
            files,
            conclusion: required(data, "conclusion")?.into(),
            verify: required(data, "verify")?.into(),
            remaining: required(data, "remaining")?.into(),
            outcome: "submitted".into(),
            ..Default::default()
        };
        let delivery = d.id.clone();
        self.change(id)?.delivery = delivery.clone();
        self.board.deliveries.insert(delivery.clone(), d);
        Ok(delivery)
    }
    fn delivery_mut(&mut self, id: &str) -> Result<&mut Delivery> {
        let key = self.task(id)?.delivery.clone();
        self.board
            .deliveries
            .get_mut(&key)
            .ok_or_else(|| Fault::missing("缺少交付记录"))
    }
    pub fn finish_delivery(&mut self, id: &str, outcome: &str) -> Result<()> {
        self.delivery_mut(id)?.outcome = outcome.into();
        Ok(())
    }
    pub fn evidence(&mut self, id: &str, result: Evidence) -> Result<()> {
        let delivery = self.delivery_mut(id)?;
        delivery.changes = result.changes;
        delivery.checks = result.checks;
        delivery.revision = result.revision;
        delivery.diff = result.diff;
        Ok(())
    }
    pub fn review(&mut self, id: &str, failure: &str) -> Result<Id> {
        let t = self.task(id)?;
        let title = format!("验收「{}」", t.title);
        let d = self
            .board
            .deliveries
            .get(&t.delivery)
            .ok_or_else(|| Fault::missing("缺少交付记录"))?;
        let body = json!({"delivery":d.id,"conclusion":d.conclusion,"changes":d.changes,"checks":d.checks,
            "verify":d.verify,"remaining":d.remaining,"revision":d.revision,"diff":d.diff,"failure":failure});
        let files = d.files.clone();
        self.finish_delivery(id, "review")?;
        Ok(self.insert_letter(id, Kind::Review, title, body, files, "system"))
    }
    pub fn passed(&mut self, id: &str, result: Evidence) -> Result<()> {
        self.evidence(id, result)?;
        self.change(id)?.check_failures = 0;
        if !self.task(id)?.pending.is_empty() {
            self.finish_delivery(id, "superseded")?;
            return self.move_to(id, Action::Rework);
        }
        if independent(self.board, self.task(id)?) {
            self.move_to(id, Action::Ready)?;
            self.review(id, "")?;
        } else {
            self.finish_delivery(id, "integrated")?;
            let t = self.change(id)?;
            t.workspace.merged = t.has_branch();
            self.move_to(id, Action::Complete)?;
            self.wake_parent(id)?;
        }
        Ok(())
    }

    pub fn failed_check(&mut self, id: &str, reason: &str) -> Result<()> {
        self.delivery_mut(id)?.checks = reason.into();
        self.finish_delivery(id, "failed")?;
        let t = self.change(id)?;
        t.check_failures += 1;
        self.system(id, format!("检查或合并失败，请修复后重新交付。\n{reason}"))?;
        if self.task(id)?.check_failures >= CHECK_FAILURES {
            self.confirm(
                id,
                "连续三次检查或合并失败，继续吗？",
                reason,
                "同意后清零失败次数并继续，不同意则取消。",
                "check",
            )
        } else {
            self.move_to(id, Action::Rework)
        }
    }

    pub fn landed(&mut self, id: &str, result: Result<Evidence>) -> Result<()> {
        let t = self.change(id)?;
        t.merging = false;
        let finished = t.status == Status::Completed;
        match result {
            Ok(report) => {
                t.workspace.merged = true;
                t.error.clear();
                self.evidence(id, report)?;
                self.finish_delivery(id, "merged")?;
                if !finished {
                    self.move_to(id, Action::Complete)?;
                    self.wake_parent(id)?;
                }
            }
            Err(error) => {
                t.error = error.message.clone();
                if !finished {
                    self.review(id, &error.message)?;
                }
            }
        }
        Ok(())
    }
}
