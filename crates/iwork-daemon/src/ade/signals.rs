use super::*;

const MAX_FRAGMENT: usize = 128 * 1024;

impl Writer {
    pub(super) fn checkpoints(&mut self) -> Result<()> {
        for output in self.streams.values_mut() {
            if output.dirty && output.checkpointed.elapsed() >= Duration::from_millis(250) {
                self.db.checkpoint(&output.record)?;
                output.dirty = false;
                output.checkpointed = Instant::now();
            }
        }
        Ok(())
    }
    pub(super) fn flush(&mut self, task: &str) -> Result<()> {
        let Some(stream) = self.streams.get(task) else {
            return Ok(());
        };
        let record = stream.record.clone();
        self.change(|e| {
            if task == ORCHESTRATOR && record.message.role == "agent" {
                let key = &e.board.reception.current;
                if let Some(idea) = e.board.ideas.get_mut(key) {
                    idea.reply.push_str(&record.message.text);
                }
            }
            e.records.push(record);
            Ok(())
        })?;
        self.streams.remove(task);
        Ok(())
    }
    fn append(&mut self, task: &str, role: &str, text: String) -> Result<()> {
        if self.streams.get(task).is_some_and(|s| {
            s.record.message.role != role || s.record.message.text.len() + text.len() > MAX_FRAGMENT
        }) {
            self.flush(task)?;
        }
        let task_id = if task == ORCHESTRATOR {
            self.board.reception.current.clone()
        } else {
            task.to_owned()
        };
        let stream = self.streams.entry(task.into()).or_insert_with(|| Output {
            record: Record {
                task: task_id.clone(),
                message: Message {
                    id: id(),
                    role: role.into(),
                    at: now(),
                    ..Default::default()
                },
            },
            checkpointed: Instant::now(),
            dirty: false,
        });
        stream.dirty = true;
        stream.record.message.text.push_str(&text);
        transient(
            &self.publisher,
            pb::AdeDelta {
                task: task_id,
                message_id: stream.record.message.id.clone(),
                role: role.into(),
                text,
            },
        );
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
        let vendor = self.runs[task].vendor.clone();
        match signal {
            Signal::Text(text) => self.append(task, "agent", text)?,
            Signal::Thought(text) => self.append(task, "thought", text)?,
            Signal::Tool(text) => {
                self.append(task, "tool", text)?;
                self.flush(task)?;
            }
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
                self.change(|e| {
                    if task == ORCHESTRATOR {
                        e.board.reception.session = session;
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
                    }
                    Ok(())
                })?;
            }
            Signal::Quota(q) => {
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
                if self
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
