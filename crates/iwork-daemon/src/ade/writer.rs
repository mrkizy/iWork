use super::*;
use iwork_host::project_files::{FsProjectDirectories, FsProjectMarkerStore};
use iwork_ports::vcs::{CloneProgress, ProgressSink};
use iwork_vcs_git::GitVcs;

struct Progress(Publisher);
impl ProgressSink for Progress {
    fn progress(&self, p: CloneProgress) {
        transient(
            &self.0,
            pb::AdeDelta {
                role: "clone".into(),
                text: format!("{} {}%", p.phase, p.percent),
                ..Default::default()
            },
        )
    }
}

impl Writer {
    /// 调用方只持有候选状态，事务失败不必做内存回滚。
    pub(super) fn transact(
        &mut self,
        key: &str,
        actor: &str,
        mutate: impl FnOnce(&mut Edit<'_>) -> Result<Value>,
    ) -> Result<Receipt> {
        if let Some(r) = self.db.receipt(key)? {
            return Ok(r);
        }
        let mut next = (*self.board).clone();
        let mut edit = Edit::new(&mut next, now(), id);
        let answer = mutate(&mut edit)?;
        let at = edit.now;
        let mut records = edit.records;
        // 用户插话和外部答复到达时，先前已经显示的正文也必须排在它们前面。
        // 按任务纳入同一事务。事务提交前仍可用原缓冲重试。
        let mut earlier = Vec::new();
        let mut sealed = BTreeSet::new();
        for record in &records {
            if let Some(outputs) = self.streams.get(&record.task)
                && sealed.insert(record.task.clone())
            {
                earlier.extend(outputs.iter().map(|s| s.record.clone()));
            }
        }
        if !earlier.is_empty() {
            earlier.append(&mut records);
            records = earlier;
        }
        let receipt = self.db.commit(Commit {
            key,
            actor,
            at,
            answer: &answer,
            previous: &self.board,
            current: &next,
            records: &records,
        })?;
        for task in sealed {
            self.streams.remove(&task);
        }
        let notify = next
            .letters
            .iter()
            .any(|(id, l)| l.state == LetterState::Pending && !self.board.letters.contains_key(id));
        self.board = Arc::new(next);
        if notify {
            tokio::spawn(notification());
        }
        *self
            .addr
            .view
            .write()
            .map_err(|_| Fault::internal("写入后台视图失败"))? = (receipt.last, self.board.clone());
        while self.head < receipt.last {
            let page = self.db.replay(self.head, receipt.last, 256)?;
            if page.is_empty() {
                return Err(Fault::internal("事件序号出现缺口"));
            }
            for event in page {
                self.head = event.seq;
                self.publisher.publish(Published::Persisted(routed(event)));
            }
        }
        Ok(receipt)
    }
    pub(super) fn change(
        &mut self,
        mutate: impl FnOnce(&mut Edit<'_>) -> Result<()>,
    ) -> Result<()> {
        self.transact(&id(), "system", |e| {
            mutate(e)?;
            Ok(Value::Null)
        })?;
        Ok(())
    }

    pub(super) fn recover(&mut self) -> Result<()> {
        let checkpoints = self.db.checkpoints()?;
        self.change(|e| {
            e.records.extend(checkpoints);
            e.recover()?;
            for project in e.board.projects.values_mut() {
                project.missing = !Path::new(&project.path).is_dir();
            }
            Ok(())
        })?;
        self.reconcile_merges()
    }

    pub(super) async fn run(
        mut self,
        mut rx: mpsc::Receiver<Event>,
        shutdown: CancellationToken,
    ) -> Result<()> {
        self.detect();
        let mut tick = tokio::time::interval(Duration::from_millis(250));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut refresh = Instant::now();
        loop {
            tokio::select! {
                _=shutdown.cancelled()=>break,
                _=tick.tick()=>{
                    self.checkpoints()?;
                    if refresh.elapsed()>=Duration::from_secs(10){
                        refresh=Instant::now();
                        let changes=self.board.projects.values().filter(|p|!p.removed&&p.missing==Path::new(&p.path).is_dir()).map(|p|p.id.clone()).collect::<Vec<_>>();
                        if !changes.is_empty(){self.change(|e|{for key in changes{let p=e.board.projects.get_mut(&key).unwrap();p.missing = !p.missing;}Ok(())})?;}
                    }
                }
                event=rx.recv()=>{
                    let Some(event)=event else{break};
                    self.accept(event)?;
                }
            }
            self.schedule()?;
        }
        for r in self.runs.values() {
            r.cancel.cancel()
        }
        self.forms.clear();
        let deadline = tokio::time::sleep(Duration::from_secs(10));
        tokio::pin!(deadline);
        while !self.runs.is_empty() {
            tokio::select! {
                _=&mut deadline=>break,
                event=rx.recv()=>match event{
                    Some(Event::Finished{task,..}|Event::Checked{task,..})=>{self.runs.remove(&task);}
                    Some(Event::Signal{reply,..})=>{let _=reply.send(Err(offline()));}
                    Some(_)=>{}
                    None=>break
                }
            }
        }
        for task in self.streams.keys().cloned().collect::<Vec<_>>() {
            self.flush(&task)?;
        }
        Ok(())
    }

    fn accept(&mut self, event: Event) -> Result<()> {
        match event {
            Event::Command {
                key,
                op,
                args,
                files,
                reply,
            } => {
                if let Some(r) = self.db.receipt(&key)? {
                    let _ = reply.send(Ok(r));
                    return Ok(());
                }
                if project::adding(&op) {
                    if !self.processing.insert(key.clone()) {
                        let _ = reply.send(Err(Fault::conflict("该命令正在处理")));
                        return Ok(());
                    }
                    let addr = self.addr.clone();
                    let board = self.board.clone();
                    let sink = Progress(self.publisher.clone());
                    tokio::spawn(async move {
                        let service = project::ProjectService {
                            vcs: &GitVcs::default(),
                            dirs: &FsProjectDirectories,
                            markers: &FsProjectMarkerStore,
                            default_dir: &addr.root.join("projects"),
                        };
                        let project = match id().parse() {
                            Ok(new) => service.prepare(&board, new, &op, &args, sink).await,
                            Err(e) => Err(error(e)),
                        };
                        if addr
                            .post(Event::Register {
                                key,
                                project,
                                reply,
                            })
                            .await
                            .is_err()
                        {
                            tracing::warn!("registration stopped")
                        }
                    });
                    return Ok(());
                }
                let spaces = self.spaces.clone();
                let prior = self.board.settings.autostart;
                let result = self.transact(&key, "user", |e| {
                    if op == "detect" {
                        return Ok(Value::Null);
                    }
                    Application {
                        edit: e,
                        spaces: &spaces,
                    }
                    .user(&op, args, files)
                });
                if result.is_ok() {
                    if op == "detect" {
                        self.detect()
                    }
                    if prior != self.board.settings.autostart {
                        self.autostart()
                    }
                }
                let _ = reply.send(result);
            }
            Event::Register {
                key,
                project,
                reply,
            } => {
                self.processing.remove(&key);
                let spaces = self.spaces.clone();
                let result = project.and_then(|p| {
                    self.transact(&key, "user", |e| {
                        Application {
                            edit: e,
                            spaces: &spaces,
                        }
                        .register(p)
                    })
                });
                let _ = reply.send(result);
            }
            Event::Signal {
                task,
                attempt,
                signal,
                reply,
            } => {
                if self
                    .runs
                    .get(&task)
                    .is_none_or(|r| r.attempt != attempt || r.cancel.is_cancelled())
                {
                    let _ = reply.send(Err(Fault::conflict("会话已结束")));
                } else {
                    if matches!(
                        signal,
                        Signal::Chunk { .. }
                            | Signal::Plan { .. }
                            | Signal::Tool(_)
                            | Signal::Question(_)
                            | Signal::Invoke { .. }
                            | Signal::Usage(_)
                    ) && self.board.tasks.get(&task).is_some_and(|t| {
                        t.form.is_empty() && (!t.inflight.is_empty() || !t.unconfirmed.is_empty())
                    }) {
                        self.change(|e| e.acknowledge_input(&task))?;
                    }
                    if let Signal::Question(form) = signal {
                        self.question(&task, form, reply)?;
                    } else {
                        let result = self.signal(&task, &attempt, signal);
                        let _ = reply.send(result);
                    }
                }
            }
            Event::Finished {
                task,
                attempt,
                result,
            } => {
                if self.runs.get(&task).is_some_and(|r| r.attempt == attempt) {
                    self.runs.remove(&task);
                    self.forms.remove(&task);
                    self.flush(&task)?;
                    self.finish(&task, result)?;
                }
            }
            Event::Checked {
                task,
                landing,
                result,
            } => {
                self.runs.remove(&task);
                self.checked(&task, landing, result)?;
            }
            Event::Providers(providers) => {
                self.detecting = false;
                self.detected = true;
                self.change(|e| {
                    for mut p in providers {
                        if let Some(old) = e
                            .board
                            .providers
                            .get(&p.id)
                            .filter(|old| p.available && p.version == old.version)
                        {
                            p.models.clone_from(&old.models);
                            p.model.clone_from(&old.model);
                            p.efforts.clone_from(&old.efforts);
                            p.quota.clone_from(&old.quota);
                            p.images = old.images;
                            p.image_support_known = old.image_support_known;
                        }
                        e.board.providers.insert(p.id.clone(), p);
                    }
                    Ok(())
                })?;
            }
            Event::Catalog(p) => {
                if self
                    .board
                    .providers
                    .get(&p.id)
                    .is_some_and(|v| v.available && p.version == v.version)
                {
                    self.change(|e| {
                        let info = e.board.providers.get_mut(&p.id).unwrap();
                        info.models = p.models;
                        info.efforts = p.efforts;
                        info.images = p.images;
                        info.image_support_known = p.image_support_known;
                        info.model = p.model;
                        if !p.quota.is_empty() {
                            info.quota = p.quota;
                        }
                        Ok(())
                    })?;
                }
            }
            Event::ExternalError(text) => self.diagnostic(&text),
        }
        Ok(())
    }
    pub(super) fn diagnostic(&self, text: &str) {
        tracing::warn!(length = text.len(), "external operation failed");
        transient(
            &self.publisher,
            pb::AdeDelta {
                role: "diagnostic".into(),
                text: text.into(),
                ..Default::default()
            },
        )
    }
    fn autostart(&self) {
        let addr = self.addr.clone();
        let enabled = self.board.settings.autostart;
        tokio::spawn(async move {
            if let Err(e) = boot::autostart(enabled).await {
                let _ = addr.post(Event::ExternalError(e.message)).await;
            }
        });
    }
    fn schedule(&mut self) -> Result<()> {
        for (task, r) in &self.runs {
            if self
                .board
                .tasks
                .get(task)
                .is_some_and(|t| t.status == Status::Cancelling)
            {
                r.cancel.cancel();
                self.forms.remove(task);
            }
        }
        if !self.detected {
            return Ok(());
        }
        if self.forms.contains_key(ORCHESTRATOR)
            && self
                .board
                .letters
                .get(&self.board.reception.form)
                .is_some_and(|l| l.state == LetterState::Answered)
        {
            self.resume_form(ORCHESTRATOR)?;
        }
        if !self.runs.contains_key(ORCHESTRATOR) && !self.board.reception.queue.is_empty() {
            self.dispatch()?
        }
        loop {
            let busy = self
                .runs
                .keys()
                .filter(|k| k.as_str() != ORCHESTRATOR && !self.forms.contains_key(*k))
                .cloned()
                .collect();
            match next_work(&self.board, &busy) {
                Some(Work::Run(task)) => self.launch(&task)?,
                Some(Work::Dependency(task, dep)) => {
                    self.change(|e| e.block_dependency(&task, &dep))?
                }
                Some(Work::Stop(task)) => self.change(|e| e.stopped(&task))?,
                Some(Work::ResumeForm(task)) => self.resume_form(&task)?,
                Some(Work::Check(task)) => self.check(&task, false)?,
                Some(Work::Land(task)) => self.check(&task, true)?,
                None => return Ok(()),
            }
        }
    }
}

/// 不把信件标题、项目名或用户原话放到锁屏通知。
async fn notification() {
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = tokio::process::Command::new("/usr/bin/osascript");
        c.args([
            "-e",
            r#"display notification "收件箱有新的待答复信件" with title "iWork""#,
        ]);
        c
    };
    #[cfg(not(target_os = "macos"))]
    let mut cmd = {
        let mut c = tokio::process::Command::new("notify-send");
        c.args(["--app-name=iWork", "iWork", "收件箱有新的待答复信件"]);
        c
    };
    if !matches!(tokio::time::timeout(Duration::from_secs(5),cmd.kill_on_drop(true).output()).await,Ok(Ok(out)) if out.status.success())
    {
        tracing::warn!("system notification unavailable");
    }
}
