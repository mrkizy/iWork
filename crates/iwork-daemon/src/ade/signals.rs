use super::*;

const MAX_FRAGMENT: usize = 128 * 1024;
const MAX_RECORDS: usize = 32;

/// 只在给定来源与消息编号都相同的情况下跨过其他记录拼接。
fn fragment(outputs: &[Output], role: &str, source: &str, message: &str) -> Option<usize> {
    if role == "tool" {
        return None;
    }
    let same =
        |s: &Output| s.source == source && s.message == message && s.record.message.role == role;
    if let [single] = outputs {
        return same(single).then_some(0);
    }
    if message.is_empty() {
        return outputs
            .last()
            .filter(|s| same(s))
            .map(|_| outputs.len() - 1);
    }
    outputs.iter().rposition(same)
}

impl Output {
    fn publish(&mut self, publisher: &Publisher, mut text: String) {
        self.dirty = true;
        let separate = self.home_paragraph && self.record.message.text.is_empty();
        self.record.message.text.push_str(&text);
        if separate {
            text.insert_str(0, "\n\n");
        }
        transient(
            publisher,
            pb::AdeDelta {
                task: self.record.task.clone(),
                message_id: self.record.message.id.clone(),
                role: self.record.message.role.clone(),
                text,
            },
        );
    }
}

impl Writer {
    pub(super) fn checkpoints(&mut self) -> Result<()> {
        for output in self.streams.values_mut().flatten() {
            if output.dirty && output.checkpointed.elapsed() >= Duration::from_millis(250) {
                self.db.checkpoint(&output.record)?;
                output.dirty = false;
                output.checkpointed = Instant::now();
            }
        }
        Ok(())
    }
    pub(super) fn flush(&mut self, task: &str) -> Result<()> {
        // 显式封存的输出本身就是本次完整记录，不再作为较早的缓冲重复追加。
        let Some(outputs) = self.streams.remove(task) else {
            return Ok(());
        };
        let records: Vec<_> = outputs.iter().map(|s| s.record.clone()).collect();
        let mut reply = String::new();
        if task == ORCHESTRATOR {
            for s in outputs.iter().filter(|s| s.record.message.role == "agent") {
                if s.home_paragraph {
                    reply.push_str("\n\n");
                }
                reply.push_str(&s.record.message.text);
            }
        }
        let result = self.change(|e| {
            if !reply.is_empty()
                && let Some(idea) = e.board.ideas.get_mut(&e.board.reception.current)
            {
                idea.reply.push_str(&reply);
            }
            e.records.extend(records);
            Ok(())
        });
        if result.is_err() {
            self.streams.insert(task.into(), outputs);
        }
        result
    }
    fn append(
        &mut self,
        task: &str,
        role: &str,
        source: Id,
        message: Id,
        text: String,
    ) -> Result<()> {
        let mut continued = false;
        if let Some(outputs) = self.streams.get_mut(task) {
            let bytes = match outputs.as_slice() {
                [one] => one.record.message.text.len(),
                many => many.iter().map(|s| s.record.message.text.len()).sum(),
            };
            if let Some(index) = fragment(outputs, role, &source, &message) {
                if bytes + text.len() <= MAX_FRAGMENT {
                    outputs[index].publish(&self.publisher, text);
                    return Ok(());
                }
                continued = true;
            }
            // 单路正文换到新消息即可封存。已编号的正文中间可能穿插其他会话和工具。
            let unfinished = outputs
                .iter()
                .any(|s| !s.message.is_empty() && (s.source != source || role == "tool"));
            if bytes + text.len() > MAX_FRAGMENT || outputs.len() >= MAX_RECORDS || !unfinished {
                self.flush(task)?;
            }
        }
        let task_id = if task == ORCHESTRATOR {
            self.board.reception.current.clone()
        } else {
            task.to_owned()
        };
        // 只对总入口显示的段落加空行。切分长消息和同一编号的片段都不产生新段落。
        let home_paragraph = task == ORCHESTRATOR
            && role == "agent"
            && !continued
            && self
                .home_message
                .replace(message.clone())
                .is_some_and(|previous| message.is_empty() || previous != message);
        let mut stream = Output {
            home_paragraph,
            source,
            message,
            record: Record {
                task: task_id,
                message: Message {
                    id: id(),
                    role: role.into(),
                    at: now(),
                    ..Default::default()
                },
            },
            checkpointed: Instant::now(),
            dirty: false,
        };
        stream.publish(&self.publisher, text);
        let outputs = self.streams.entry(task.into()).or_default();
        outputs.push(stream);
        if role == "tool" && outputs.len() == 1 {
            self.flush(task)?;
        }
        Ok(())
    }

    fn tool_files(&self, task: &str, args: &Value) -> Result<Vec<FileRef>> {
        let Some(paths) = args.get("files") else {
            return Ok(vec![]);
        };
        let paths = paths
            .as_array()
            .ok_or_else(|| Fault::invalid("files 必须是文件路径列表"))?;
        let cwd = &self
            .board
            .tasks
            .get(task)
            .ok_or_else(|| Fault::invalid("此会话不能读取任务附件"))?
            .workspace
            .path;
        paths
            .iter()
            .map(|path| {
                let name = path
                    .as_str()
                    .ok_or_else(|| Fault::invalid("附件路径必须是字符串"))?;
                self.addr.files.import(&Path::new(cwd).join(name))
            })
            .collect()
    }
    fn invoke(
        &mut self,
        task: &str,
        attempt: &str,
        request: &str,
        tool: &str,
        args: Value,
    ) -> Result<Value> {
        let key = format!("mcp/{attempt}/{request}");
        if let Some(receipt) = self.db.receipt(&key)? {
            return decode(receipt.answer);
        }
        self.flush(task)?;
        let spaces = self.spaces.clone();
        let files = self.tool_files(task, &args);
        let result = self.transact(&key, task, |e| {
            let files = files?;
            let value = Application {
                edit: e,
                spaces: &spaces,
            }
            .tool(task, tool, args, files)?;
            Ok(json!({"result":value}))
        });
        match result {
            Ok(receipt) => decode(receipt.answer),
            Err(f) if f.code != Code::Internal => {
                self.transact(&key, task, |e| {
                    if task != ORCHESTRATOR && e.board.tasks.contains_key(task) {
                        let detail = format!("{tool} 未成功。{}", f.message);
                        e.record(task, e.message("error", detail, vec![]));
                    }
                    Ok(json!({"error":f}))
                })?;
                Err(f)
            }
            Err(f) => Err(f),
        }
    }
    pub(super) fn signal(&mut self, task: &str, attempt: &str, signal: Signal) -> Result<Value> {
        match signal {
            Signal::Chunk {
                source,
                message,
                thought,
                text,
            } => {
                let role = if thought {
                    "thought"
                } else if source.is_empty() {
                    "agent"
                } else {
                    "subagent"
                };
                self.append(task, role, source, message, text)?;
            }
            Signal::Plan {
                source,
                message,
                text,
            } => {
                let role = if source.is_empty() {
                    "plan"
                } else {
                    "subagent_plan"
                };
                self.append(task, role, source, message, text)?;
            }
            Signal::Tool(text) => self.append(task, "tool", String::new(), String::new(), text)?,
            Signal::Invoke {
                request,
                tool,
                args,
            } => return self.invoke(task, attempt, &request, &tool, args),
            Signal::Started {
                session,
                model,
                models,
                efforts,
                images,
            } => {
                let vendor = self.runs[task].vendor.clone();
                self.change(|e| {
                    if task == ORCHESTRATOR {
                        e.board.reception.session = session;
                        if let Some(idea) = e.board.ideas.get_mut(&e.board.reception.current) {
                            idea.actual_model.clone_from(&model);
                        }
                    } else {
                        let t = e.change(task)?;
                        t.session = session;
                        t.actual_model = model.clone();
                        t.error.clear();
                    }
                    if let Some(p) = e.board.providers.get_mut(&vendor) {
                        p.model = model;
                        p.models = models;
                        p.efforts = efforts;
                        p.images = images;
                        p.image_support_known = true;
                    }
                    Ok(())
                })?;
            }
            Signal::Quota(q) => {
                let vendor = self.runs[task].vendor.clone();
                if self
                    .board
                    .providers
                    .get(&vendor)
                    .is_some_and(|p| p.quota != q)
                {
                    self.change(|e| {
                        if let Some(p) = e.board.providers.get_mut(&vendor) {
                            p.quota = q
                        }
                        Ok(())
                    })?
                }
            }
            Signal::Model(model) => {
                if task == ORCHESTRATOR {
                    let id = &self.board.reception.current;
                    if self
                        .board
                        .ideas
                        .get(id)
                        .is_some_and(|i| i.actual_model != model)
                    {
                        self.change(|e| {
                            if let Some(idea) = e.board.ideas.get_mut(&e.board.reception.current) {
                                idea.actual_model = model;
                            }
                            Ok(())
                        })?;
                    }
                } else if self
                    .board
                    .tasks
                    .get(task)
                    .is_some_and(|t| t.actual_model != model)
                {
                    self.change(|e| {
                        e.change(task)?.actual_model = model;
                        Ok(())
                    })?
                }
            }
            Signal::Usage(u) => {
                if task != ORCHESTRATOR {
                    self.change(|e| {
                        let usage = &mut e.change(task)?.usage;
                        usage.input = usage.input.saturating_add(u.input);
                        usage.output = usage.output.saturating_add(u.output);
                        usage.cached = usage.cached.saturating_add(u.cached);
                        usage.total = usage.total.saturating_add(u.total);
                        Ok(())
                    })?;
                }
            }
            Signal::Question(_) => unreachable!("表单在调度层让出名额"),
        }
        Ok(Value::Null)
    }
}

fn decode(mut answer: Value) -> Result<Value> {
    if let Some(f) = answer.get_mut("error") {
        return Err(serde_json::from_value(f.take())?);
    }
    Ok(answer["result"].take())
}

#[cfg(test)]
mod tests;
