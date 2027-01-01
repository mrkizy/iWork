use super::*;
use iwork_app::ade::orchestrator_input;
use std::sync::Mutex;

struct Bridge {
    task: Id,
    attempt: Id,
    addr: Address,
    stop: CancellationToken,
    questions: tokio::sync::Mutex<()>,
}

impl Channel for Bridge {
    async fn signal(&self, signal: Signal) -> Result<Value> {
        // 同一厂商会话串行处理并行提问。其余流式通知无需等待表单。
        let _guard = if matches!(&signal, Signal::Question(_)) {
            Some(tokio::select! {
                lock=self.questions.lock()=>lock,
                _=self.stop.cancelled()=>return Err(Fault::new(Code::Cancelled,"任务已取消")),
            })
        } else {
            None
        };
        let (reply, rx) = oneshot::channel();
        self.addr
            .post(Event::Signal {
                task: self.task.clone(),
                attempt: self.attempt.clone(),
                signal,
                reply,
            })
            .await?;
        tokio::select! {
            result=rx=>result.map_err(|_|offline())?,
            _=self.stop.cancelled()=>Err(Fault::new(Code::Cancelled,"任务已取消"))
        }
    }
    async fn cancelled(&self) {
        self.stop.cancelled().await
    }
}

// 只建空会话获取厂商真实可选值，不为检测向模型发送用户消息。
struct Catalog(Arc<Mutex<Provider>>);
impl Channel for Catalog {
    async fn signal(&self, signal: Signal) -> Result<Value> {
        let mut info = self
            .0
            .lock()
            .map_err(|_| Fault::internal("更新厂商状态失败"))?;
        match signal {
            Signal::Started {
                models,
                model,
                efforts,
                images,
                ..
            } => {
                info.model = model;
                info.models = models;
                info.efforts = efforts;
                info.images = images;
                info.image_support_known = true;
            }
            Signal::Quota(q) => info.quota = q,
            Signal::Model(model) => info.model = model,
            _ => {}
        }
        Ok(Value::Null)
    }
    async fn cancelled(&self) {
        std::future::pending().await
    }
}

fn attachments(
    req: &mut SessionRequest,
    files: &Files,
    references: impl Iterator<Item = FileRef>,
) -> Result<()> {
    let mut embedded = 0;
    for f in references {
        let data = files.read(&f)?;
        let path = files.path(&f.sha256)?;
        req.input.push_str(&format!(
            "\n附件「{}」（{}）：{}",
            f.name,
            f.mime,
            path.display()
        ));
        // 大图片仍可由 CLI 直接读取，避免编码后超过 ACP 帧上限。
        if f.mime.starts_with("image/") && embedded + data.len() <= 4 * 1024 * 1024 {
            embedded += data.len();
            req.images.push((f.mime, data));
        }
    }
    Ok(())
}

fn begin_dispatch(board: &mut Board) {
    let r = &mut board.reception;
    r.current = r.queue.remove(0);
    let vendor = board
        .ideas
        .get(&r.current)
        .map(|idea| &idea.vendor)
        .filter(|v| !v.is_empty())
        .unwrap_or(&board.settings.vendor);
    if &r.vendor != vendor {
        r.vendor.clone_from(vendor);
        r.session.clear();
    }
}

fn dispatch_request(root: &Path, board: &Board, idea: &Idea) -> SessionRequest {
    SessionRequest {
        cwd: root.join("orchestrator"),
        vendor: board.reception.vendor.clone(),
        session: board.reception.session.clone(),
        model: idea.model.clone(),
        prompt: tools::DISPATCH_PROMPT.into(),
        input: orchestrator_input(board, idea),
        tools: tools::catalog(true),
        ..Default::default()
    }
}

impl Writer {
    pub(super) fn detect(&mut self) {
        if self.detecting {
            return;
        }
        self.detecting = true;
        let adapters = self.adapters.clone();
        let addr = self.addr.clone();
        tokio::spawn(async move {
            let providers = adapters.providers().await;
            if addr
                .post(Event::Providers(providers.clone()))
                .await
                .is_err()
            {
                return;
            }
            for p in providers.into_iter().filter(|p| p.available) {
                let cwd = addr.root.join("orchestrator");
                let req = SessionRequest {
                    cwd,
                    vendor: p.id.clone(),
                    ..Default::default()
                };
                let state = Arc::new(Mutex::new(p));
                if let Err(e) = adapters.run(req, Catalog(state.clone())).await {
                    tracing::warn!(code=?e.code,"runtime catalog unavailable");
                    continue;
                }
                let info = state.lock().map(|p| p.clone()).ok();
                if let Some(p) = info
                    && addr.post(Event::Catalog(p)).await.is_err()
                {
                    return;
                }
            }
        });
    }
    fn spawn(&mut self, task: &str, attempt: Id, req: SessionRequest) {
        let cancel = CancellationToken::new();
        let task = task.to_owned();
        let addr = self.addr.clone();
        let channel = Bridge {
            task: task.clone(),
            attempt: attempt.clone(),
            addr: addr.clone(),
            stop: cancel.clone(),
            questions: Default::default(),
        };
        self.runs.insert(
            task.clone(),
            Running {
                attempt: attempt.clone(),
                vendor: req.vendor.clone(),
                cancel,
            },
        );
        let adapters = self.adapters.clone();
        tokio::spawn(async move {
            let run = tokio::spawn(async move { adapters.run(req, channel).await });
            let result = run
                .await
                .unwrap_or_else(|_| Err(Fault::internal("厂商会话异常退出")));
            if addr
                .post(Event::Finished {
                    task,
                    attempt,
                    result,
                })
                .await
                .is_err()
            {
                tracing::warn!("session ended during shutdown")
            }
        });
    }

    pub(super) fn dispatch(&mut self) -> Result<()> {
        self.change(|e| {
            begin_dispatch(e.board);
            Ok(())
        })?;
        let r = &self.board.reception;
        let Some(idea) = self.board.ideas.get(&r.current) else {
            return self.change(|e| {
                e.board.reception.current.clear();
                Ok(())
            });
        };
        self.home_message = (!idea.reply.is_empty()).then(String::new);
        let mut req = dispatch_request(&self.addr.root, &self.board, idea);
        if let Err(e) = ensure_provider(&self.board, &req.vendor).and_then(|_| {
            attachments(
                &mut req,
                &self.addr.files,
                idea.original.files.iter().cloned(),
            )
        }) {
            return self.finish(ORCHESTRATOR, Err(e));
        }
        self.spawn(ORCHESTRATOR, id(), req);
        Ok(())
    }

    pub(super) fn launch(&mut self, task: &str) -> Result<()> {
        let spaces = self.spaces.clone();
        let attempt = id();
        let started = self.transact(&attempt, "system", |e| {
            let run = e.start(task)?;
            let workspace = ensure_provider(e.board, &e.task(task)?.vendor).and_then(|_| {
                Application {
                    edit: e,
                    spaces: &spaces,
                }
                .prepare_workspace(task)
            });
            match workspace {
                Err(f) => {
                    e.run_error(task, f.message)?;
                    Ok(Value::Null)
                }
                Ok(space) => {
                    e.change(task)?.workspace = space;
                    Ok(json!(run))
                }
            }
        })?;
        let Some(attempt) = started.answer.as_str() else {
            return Ok(());
        };
        let t = &self.board.tasks[task];
        let mut input = turn_input(t);
        if t.migrated && t.session.is_empty() {
            let mut prior = String::new();
            for (_, record) in self.db.history(&t.id, 0, 20)? {
                let m = record.message;
                if matches!(m.role.as_str(), "user" | "agent") {
                    prior.push_str(&format!(
                        "{}：{}\n",
                        m.role,
                        m.text.chars().take(500).collect::<String>()
                    ))
                }
            }
            input = format!(
                "迁移任务目标：{}\n旧对话摘要（最近消息节选）\n{prior}\n{input}",
                t.goal
            );
        }
        let mut req = SessionRequest {
            cwd: PathBuf::from(&t.workspace.path),
            vendor: t.vendor.clone(),
            session: t.session.clone(),
            model: t.model.clone(),
            effort: t.effort.clone(),
            prompt: self.board.settings.prompt.clone(),
            input,
            tools: tools::catalog(false),
            ..Default::default()
        };
        if let Err(e) = attachments(
            &mut req,
            &self.addr.files,
            t.unconfirmed
                .iter()
                .chain(&t.inflight)
                .flat_map(|m| m.files.iter().cloned()),
        ) {
            return self.finish(task, Err(e));
        }
        self.spawn(task, attempt.into(), req);
        Ok(())
    }

    pub(super) fn finish(&mut self, task: &str, result: Result<()>) -> Result<()> {
        self.change(|e| {
            e.close_form(task)?;
            if task == ORCHESTRATOR {
                let id = std::mem::take(&mut e.board.reception.current);
                if let Some(idea) = e.board.ideas.get_mut(&id) {
                    idea.done = true;
                    if let Err(f) = result {
                        idea.error = f.message;
                    }
                    if idea.reply.is_empty() && !idea.dispatched && idea.error.is_empty() {
                        idea.error = "厂商没有返回内容，请重试。".into();
                    }
                }
                return Ok(());
            }
            if e.task(task)?.status == Status::Cancelling {
                return e.stopped(task);
            }
            match result {
                Ok(()) => e.end_turn(task),
                Err(f) => e.run_error(task, f.message),
            }
        })
    }

    pub(super) fn question(&mut self, task: &str, form: Value, reply: Reply<Value>) -> Result<()> {
        if self.forms.contains_key(task) {
            let _ = reply.send(Err(Fault::conflict("该会话已有待答复表单")));
            return Ok(());
        }
        self.flush(task)?;
        self.change(|e| e.ask_form(task, form))?;
        self.forms.insert(task.into(), reply);
        Ok(())
    }
    pub(super) fn resume_form(&mut self, task: &str) -> Result<()> {
        let key = if task == ORCHESTRATOR {
            &self.board.reception.form
        } else {
            &self.board.tasks[task].form
        };
        let l = self
            .board
            .letters
            .get(key)
            .ok_or_else(|| Fault::internal("提问已丢失"))?;
        let a = l
            .answer
            .as_ref()
            .ok_or_else(|| Fault::internal("提问没有对应答复"))?;
        let response = form_response(a);
        self.change(|e| {
            e.form(task)?.clear();
            Ok(())
        })?;
        let reply = self
            .forms
            .remove(task)
            .ok_or_else(|| Fault::internal("提问会话已关闭"))?;
        if reply.send(Ok(response)).is_err() {
            tracing::warn!("elicitation channel closed")
        }
        Ok(())
    }
}

#[test]
fn ac33_a2_all_files_have_verified_paths_including_images_above_embedding_budget() {
    let tmp = tempfile::tempdir().unwrap();
    let files = Files(tmp.path().to_owned());
    let png = b"\x89PNG\r\n\x1a\n";
    let mut large = png.to_vec();
    large.resize(4 * 1024 * 1024 + 1, 0);
    let refs = [
        files.put("小.png", png).unwrap(),
        files.put("大.png", &large).unwrap(),
        files.put("记录.txt", b"ok").unwrap(),
    ];
    let mut req = SessionRequest {
        input: "原文".into(),
        ..Default::default()
    };
    attachments(&mut req, &files, refs.iter().cloned()).unwrap();
    assert!(req.input.starts_with("原文\n"));
    assert_eq!(req.images, [("image/png".into(), png.to_vec())]);
    for f in &refs {
        let path = files.path(&f.sha256).unwrap();
        assert!(
            req.input
                .contains(&format!("「{}」（{}）：{}", f.name, f.mime, path.display()))
        );
    }
    std::fs::write(files.path(&refs[0].sha256).unwrap(), [0; 8]).unwrap();
    let mut damaged = SessionRequest::default();
    assert!(attachments(&mut damaged, &files, refs.into_iter()).is_err());
    assert!(damaged.images.is_empty() && damaged.input.is_empty());
}

#[tokio::test]
async fn ac33_unknown_image_support_is_distinct_from_a_negative_handshake() {
    let state = Arc::new(Mutex::new(Provider::default()));
    let catalog = Catalog(state.clone());
    let old = serde_json::to_value(Provider::default()).unwrap();
    assert!(old.get("image_support_known").is_none());
    assert!(
        !serde_json::from_value::<Provider>(old)
            .unwrap()
            .image_support_known
    );
    for images in [false, true] {
        catalog
            .signal(Signal::Started {
                session: "s".into(),
                model: "m".into(),
                models: vec![],
                efforts: vec![],
                images,
            })
            .await
            .unwrap();
        let info = state.lock().unwrap();
        assert!(info.image_support_known);
        assert_eq!(info.images, images);
    }
}

#[test]
fn r7_o5_composer_requests_use_queued_selections_and_only_resume_the_same_vendor() {
    let mut board = Board::default();
    board.settings.vendor = "after".into();
    board.reception.vendor = "before".into();
    board.reception.session = "s".into();
    let old: Idea = serde_json::from_value(json!({
        "id":"old","original":{"id":"m","text":"原话","role":"user","files":[],"at":0},
        "reply":"","candidates":[],"receipt":null,"task":"","dispatched":false,"done":false,"error":""
    })).unwrap();
    let mut first = old.clone();
    first.id = "first".into();
    first.vendor = "before".into();
    first.model = "pinned-model".into();
    first.vendor_selected = true;
    let mut second = old.clone();
    second.id = "second".into();
    second.vendor = "other".into();
    for idea in [first, second, old] {
        board.reception.queue.push(idea.id.clone());
        board.ideas.insert(idea.id.clone(), idea);
    }
    for expected in [
        ("before", "s", "pinned-model"),
        ("other", "", ""),
        ("after", "", ""),
    ] {
        begin_dispatch(&mut board);
        let idea = &board.ideas[&board.reception.current];
        let req = dispatch_request(Path::new("data"), &board, idea);
        assert_eq!((&*req.vendor, &*req.session, &*req.model), expected);
        assert!(req.input.ends_with("原话"));
        assert!(!req.input.contains("pinned-model"));
        assert!(req.effort.is_empty());
        board.reception.session = "new".into();
    }
}
