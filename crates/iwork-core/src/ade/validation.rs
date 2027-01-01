use super::*;
use serde_json::json;

#[derive(Clone, Debug, Default)]
pub struct Evidence {
    pub changes: String,
    pub revision: String,
    pub checks: String,
    pub diff: Option<FileRef>,
    pub check_log: Option<FileRef>,
}

impl Edit<'_> {
    pub fn begin_check(&mut self, id: &str) -> Result<()> {
        let t = self.change(id)?;
        if t.validation.is_some()
            || (t.status != Status::Validating && !t.merging)
            || t.delivery.is_empty()
        {
            return Err(Fault::conflict("此次交付无法开始检查"));
        }
        t.validation = Some(Validation::Running);
        Ok(())
    }

    pub fn prepare_merge(&mut self, id: &str, evidence: Evidence) -> Result<()> {
        let t = self.task(id)?;
        if t.validation != Some(Validation::Running)
            || !t.has_branch()
            || evidence.revision.is_empty()
            || (!t.merging && independent(self.board, t))
        {
            return Err(Fault::conflict("交付没有对应的已检查提交或合入请求"));
        }
        self.evidence(id, evidence)?;
        self.change(id)?.validation = Some(Validation::Integrating);
        Ok(())
    }

    pub fn reconcile_merge(&mut self, id: &str, incorporated: Result<bool>) -> Result<()> {
        let t = self.task(id)?;
        if t.validation != Some(Validation::Integrating) {
            return Err(Fault::conflict("此任务没有需要核对的合入"));
        }
        let landing = t.merging;
        match incorporated {
            Ok(true) => {
                let d = self.delivery_mut(id)?;
                let verified = Evidence {
                    changes: d.changes.clone(),
                    revision: d.revision.clone(),
                    checks: d.checks.clone(),
                    diff: d.diff.clone(),
                    check_log: d.check_log.clone(),
                };
                if landing {
                    self.landed(id, Ok(verified))
                } else {
                    self.passed(id, verified)
                }
            }
            Ok(false) => {
                self.interrupted_check(id, "合入中断，目标分支未包含本次检查的提交，工作区已保留。")
            }
            Err(error) => self.interrupted_check(
                id,
                &format!("合入中断，无法确认结果，请核对工作区。{}", error.message),
            ),
        }
    }

    pub(super) fn interrupted_check(&mut self, id: &str, reason: &str) -> Result<()> {
        if self.task(id)?.merging {
            self.landed(id, Err(Fault::conflict(reason)))
        } else {
            self.failed_check(id, reason)
        }
    }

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
        delivery.check_log = result.check_log;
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
        let mut body = json!({"delivery":d.id,"conclusion":d.conclusion,"changes":d.changes,"checks":d.checks,
            "verify":d.verify,"remaining":d.remaining,"revision":d.revision,"diff":d.diff,"failure":failure});
        if let Some(log) = &d.check_log {
            body["check_log"] = json!(log);
        }
        let files = d.files.clone();
        self.finish_delivery(id, "review")?;
        Ok(self.insert_letter(id, Kind::Review, title, body, files, "system"))
    }
    pub fn passed(&mut self, id: &str, result: Evidence) -> Result<()> {
        self.evidence(id, result)?;
        self.change(id)?.validation = None;
        self.change(id)?.check_failures = 0;
        if !self.task(id)?.pending.is_empty() {
            let number = self.delivery_mut(id)?.number;
            self.finish_delivery(id, "superseded")?;
            self.move_to(id, Action::Rework)?;
            return self.system(id,format!(
                "第 {number} 次交付已保存。还有新消息未处理，请核对最新要求，再用 iwork_submit_result 重新提交。"
            ));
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

    /// 检查返回非零。失败的交付也保留已检查的提交及证据，随后按当前阶段转移。
    pub fn rejected_check(&mut self, id: &str, evidence: Evidence) -> Result<()> {
        let t = self.task(id)?;
        if t.validation != Some(Validation::Running) {
            return Err(Fault::conflict("没有正在执行的检查"));
        }
        let landing = t.merging;
        let reason = evidence.checks.clone();
        self.evidence(id, evidence)?;
        if landing {
            self.landed(id, Err(Fault::conflict(reason)))
        } else {
            self.failed_check(id, &reason)
        }
    }

    pub fn failed_check(&mut self, id: &str, reason: &str) -> Result<()> {
        self.delivery_mut(id)?.checks = reason.into();
        self.finish_delivery(id, "failed")?;
        let t = self.change(id)?;
        t.validation = None;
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
        t.validation = None;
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
