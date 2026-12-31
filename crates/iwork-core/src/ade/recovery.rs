//! 回合中断时保留核对资料，与新消息和在途消息分别处理。
use super::*;
use serde_json::json;

pub fn turn_input(task: &Task) -> String {
    let new = input_text(&task.inflight);
    if task.unconfirmed.is_empty() {
        return new;
    }
    let context = serde_json::to_string(&task.unconfirmed).expect("消息只含可序列化字段");
    format!(
        "[iWork 系统消息]\n上次运行中断。以下是送达情况未能确认的历史记录，保留原编号供核对。\n{context}\n请先核对原会话、工作区和本任务的信件，只处理尚未完成的部分。不要重复执行已有结果的动作。\n\n{new}"
    )
}

impl Edit<'_> {
    /// 首条有效回合活动表示厂商已收到输入。并行送达的下一轮消息不受影响。
    pub fn acknowledge_input(&mut self, id: &str) -> Result<()> {
        let t = self.change(id)?;
        t.inflight.clear();
        t.unconfirmed.clear();
        Ok(())
    }

    /// 恢复不重新发出效果未明的输入，也不把已处理的信改回待答复。
    pub fn recover(&mut self) -> Result<()> {
        for id in self.board.tasks.keys().cloned().collect::<Vec<_>>() {
            let t = self.task(&id)?;
            if t.validation == Some(Validation::Running) {
                self.interrupted_check(
                    &id,
                    "后台退出导致检查中断，已停止本次检查。请核对已有进度后再提交。",
                )?;
            } else if t.status == Status::Active {
                self.interrupt_form(&id)?;
                let current = self.change(&id)?;

                current.unconfirmed.append(&mut current.inflight);
                if !current.delivery.is_empty() {
                    self.finish_delivery(&id, "interrupted")?;
                }
                self.resume_letter(
                    &id,
                    "后台意外退出。工作区和已保存的执行记录仍在，继续时会先核对已有进度。",
                )?;
            }
        }
        let id = std::mem::take(&mut self.board.reception.current);
        if self.board.ideas.contains_key(&id) {
            let interrupted = self.interrupt_form(ORCHESTRATOR)?;
            let idea = self.board.ideas.get_mut(&id).expect("已核对想法编号");
            idea.done = true;
            if let Some(question) = interrupted {
                idea.interrupted_form = question;
                idea.error = "上次提问时连接中断，仍可在收件箱答复原问题。".into();
            } else if idea.task.is_empty() && idea.candidates.is_empty() {
                idea.error = "上次分派中断，请检查任务树后重试。".into()
            }
        } else {
            self.close_form(ORCHESTRATOR)?;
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
