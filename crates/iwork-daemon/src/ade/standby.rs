//! 仅保留刚结束回合的空闲连接。等待与答复仍由任务和信件的持久状态决定。
use super::*;

const MAX_IDLE: usize = 2;
const KEEP_ALIVE: Duration = Duration::from_secs(120);

pub(super) struct Idle {
    until: Instant,
    next: oneshot::Sender<SessionRequest>,
}

impl Writer {
    pub(super) fn park(
        &mut self,
        task: &str,
        worker: &str,
        next: oneshot::Sender<SessionRequest>,
    ) -> Result<()> {
        let Some(run) = self.runs.get(task) else {
            return Ok(());
        };
        let Some(t) = self.board.tasks.get(task) else {
            return Ok(());
        };
        if run.worker != worker
            || run.idle.is_some()
            || run.cancel.is_cancelled()
            || next.is_closed()
            || t.status != Status::Active
            || t.session.is_empty()
            || !t.delivery.is_empty()
            || !t.form.is_empty()
            || (t.pending.is_empty() && !pending(&self.board, task))
            || self.runs.values().filter(|r| r.idle.is_some()).count() >= MAX_IDLE
        {
            return Ok(());
        }
        self.flush(task)?;
        self.finish(task, Ok(()))?;
        self.runs.get_mut(task).expect("上面已核对进程").idle = Some(Idle {
            until: Instant::now() + KEEP_ALIVE,
            next,
        });
        Ok(())
    }

    /// 只有调度器分配了新名额并持久化新回合，才能把请求交给空闲进程。
    pub(super) fn offer(&mut self, task: &str, req: SessionRequest) -> Option<SessionRequest> {
        let Some(idle) = self.runs.get_mut(task).and_then(|r| r.idle.take()) else {
            return Some(req);
        };
        // 空闲进程恰好离线时，发送失败会交还整条未投递的请求，可走常规恢复。
        idle.next.send(req).err()
    }

    pub(super) fn expire_idle(&mut self, now: Instant) {
        for (task, r) in &self.runs {
            let status = self.board.tasks.get(task).map(|t| t.status);
            if status == Some(Status::Cancelling)
                || r.idle.as_ref().is_some_and(|idle| {
                    now >= idle.until
                        || idle.next.is_closed()
                        || !matches!(
                            status,
                            Some(Status::Active | Status::Blocked | Status::Queued)
                        )
                })
            {
                r.cancel.cancel();
                self.forms.remove(task);
            }
        }
    }

    pub(super) fn busy(&self) -> BTreeSet<Id> {
        self.runs
            .iter()
            .filter(|(key, r)| {
                key.as_str() != ORCHESTRATOR
                    && !self.forms.contains_key(*key)
                    && (r.idle.is_none() || r.cancel.is_cancelled())
            })
            .map(|(key, _)| key.clone())
            .collect()
    }

    pub(super) fn exited(&mut self, task: &str, worker: &str, result: Result<()>) -> Result<()> {
        if self.runs.get(task).is_none_or(|r| r.worker != worker) {
            return Ok(());
        }
        let run = self.runs.remove(task).expect("上面已核对进程");
        self.forms.remove(task);
        self.flush(task)?;
        if run.idle.is_none()
            || self
                .board
                .tasks
                .get(task)
                .is_some_and(|t| t.status == Status::Cancelling)
        {
            return self.finish(task, result);
        }
        // 空闲回合已结束，不能对第二次退出再推进一次任务或撤回待答复的信。
        if let Err(fault) = result {
            tracing::warn!(code=?fault.code,"idle session disconnected");
            if fault.code == Code::Internal {
                self.diagnostic(&fault.message);
            }
        }
        Ok(())
    }
}
