//! 经产品写入路径核实同一 ACP 会话内的重复请求。用实际 SQLite，断开后重新读取回执。
use super::*;
use iwork_ipc::{
    peer::SelfIdentity,
    server::{Server, ServerConfig},
};
use iwork_store::DataDir;

#[test]
fn i5_r4_unsent_reply_survives_missing_runtime_workspace_or_attachment() {
    for (problem, cause) in [
        ("provider", "不可用"),
        ("workspace", "创建目录"),
        ("attachment", "制品读写失败"),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let dir = DataDir::from_root(tmp.path().join("data"));
        let mut w = open(&dir);
        let reply = Message {
            id: "rain".into(),
            role: "system".into(),
            text: "按雨量排序".into(),
            files: vec![FileRef {
                name: "rain.png".into(),
                mime: "image/png".into(),
                sha256: "c".repeat(64),
                size: 1,
                ..Default::default()
            }],
            ..Default::default()
        };
        w.change(|e| {
            e.board.providers.insert(
                "vendor".into(),
                Provider {
                    id: "vendor".into(),
                    available: problem != "provider",
                    ..Default::default()
                },
            );
            e.board.projects.insert(
                "p".into(),
                Project {
                    id: "p".into(),
                    path: dir.root().to_string_lossy().into(),
                    ..Default::default()
                },
            );
            e.board.tasks.insert(
                "a".into(),
                Task {
                    id: "a".into(),
                    project: "p".into(),
                    status: Status::Queued,
                    session: "old-session".into(),
                    vendor: "vendor".into(),
                    pending: vec![reply.clone()],
                    ..Default::default()
                },
            );
            Ok(())
        })
        .unwrap();
        if problem == "workspace" {
            std::fs::create_dir_all(dir.root().join("tasks")).unwrap();
            std::fs::write(dir.root().join("tasks/a"), "conflict").unwrap();
        }
        let db = rusqlite::Connection::open(dir.db_path()).unwrap();
        let states = || {
            db.query_row(
                "SELECT delivery || '/' || consumption FROM ade_outbox WHERE id='rain'",
                [],
                |row| row.get::<_, String>(0),
            )
            .unwrap()
        };
        for times in 1..=3 {
            w.launch("a").unwrap();
            assert!(w.runs.is_empty(), "{problem}");
            let t = &w.board.tasks["a"];
            assert_eq!(t.failures, times);
            assert!(t.error.contains(cause), "{problem}: {}", t.error);
            assert_eq!(t.pending, std::slice::from_ref(&reply), "{problem}");
            assert!(t.inflight.is_empty() && t.unconfirmed.is_empty());
            assert_eq!(states(), "queued/unknown");
        }
        assert_eq!(w.board.tasks["a"].status, Status::Failed);
        drop(w);
        let mut w = open(&dir);
        w.change(|e| e.retry("a")).unwrap();
        w.change(|e| e.start("a").map(drop)).unwrap();
        let task = &w.board.tasks["a"];
        assert_eq!(task.inflight[0], reply);
        assert_eq!(turn_input(task).matches("按雨量排序").count(), 1);
        assert_eq!(states(), "dispatched/unknown");
        w.change(|e| e.acknowledge_input("a")).unwrap();
        assert_eq!(states(), "accepted_by_runtime/evidenced_consumed");
    }
}

fn open(dir: &DataDir) -> Writer {
    let db = TaskStore::open(dir, now(), "vendor").unwrap();
    let head = db.head().unwrap();
    let board = Arc::new(db.load().unwrap());
    let root = dir.root().to_owned();
    let addr = Address {
        tx: mpsc::channel(1).0,
        view: Arc::new(RwLock::new((head, board.clone()))),
        files: Files(root.clone()),
        path: dir.db_path(),
        root: root.clone(),
    };
    let (_, publisher) = Server::new(
        ServerConfig::new("test"),
        SelfIdentity::detect().unwrap(),
        ipc::Handler::new(addr.clone()),
        addr.clone(),
    );
    Writer {
        db,
        board,
        addr,
        head,
        publisher,
        spaces: TaskWorkspaces(root.clone()),
        adapters: Adapters::new(root),
        runs: Default::default(),
        forms: Default::default(),
        streams: Default::default(),
        home_message: None,
        processing: Default::default(),
        detection: Default::default(),
        detected: false,
    }
}

#[test]
fn a3_rechecking_the_same_version_or_restarting_invalidates_old_account_models() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(tmp.path().join("data"));
    let mut w = open(&dir);
    let provider = Provider {
        id: "vendor".into(),
        version: "9.8.7".into(),
        available: true,
        ..Default::default()
    };
    let old = Provider {
        models: vec!["previous".into()],
        model: "previous".into(),
        efforts: vec!["previous".into()],
        quota: "previous".into(),
        ..provider.clone()
    };
    let remember = |w: &mut Writer| {
        w.change(|e| {
            e.board.providers.insert("vendor".into(), old.clone());
            Ok(())
        })
        .unwrap()
    };
    let invalidated = |w: &Writer| {
        let p = &w.board.providers["vendor"];
        assert!(p.models.is_empty() && p.model.is_empty());
        assert!(p.efforts.is_empty() && p.quota.is_empty());
    };
    remember(&mut w);
    w.accept(Event::Providers(vec![provider])).unwrap();
    invalidated(&w);
    remember(&mut w);
    drop(w);
    let mut w = open(&dir);
    w.recover().unwrap();
    invalidated(&w);
}

#[test]
fn a3_v4_root_model_update_wins_over_an_older_probe_and_roundtrips_once() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(tmp.path().join("data"));
    let mut w = running(&dir);
    let p = Provider {
        id: "vendor".into(),
        version: "9.8.7".into(),
        available: true,
        ..Default::default()
    };
    w.accept(Event::Providers(vec![p.clone()])).unwrap();
    let update = Signal::Model {
        current: Some("version-3".into()),
        models: Some(vec![ModelChoice {
            id: "variant".into(),
            name: "Choice".into(),
        }]),
    };
    w.signal("a", "one", update.clone()).unwrap();
    let head = w.head;
    w.signal("a", "one", update).unwrap();
    w.accept(Event::Catalog(Provider {
        catalog_status: CatalogStatus::Failed,
        ..p.clone()
    }))
    .unwrap();
    w.accept(Event::DetectionDone).unwrap();
    assert_eq!(w.head, head);
    drop(w);
    let mut w = open(&dir);
    let info = &w.board.providers["vendor"];
    assert_eq!(info.model, "version-3");
    assert_eq!(info.models, ["variant"]);
    assert_eq!(info.model_names["variant"], "Choice");
    assert_eq!(info.catalog_status, CatalogStatus::Ready);
    w.accept(Event::Providers(vec![p.clone()])).unwrap();
    assert_eq!(
        w.board.providers["vendor"].catalog_status,
        CatalogStatus::Loading
    );
    w.accept(Event::Catalog(Provider {
        version: "1.0".into(),
        ..p.clone()
    }))
    .unwrap();
    assert_eq!(
        w.board.providers["vendor"].catalog_status,
        CatalogStatus::Loading
    );
    w.accept(Event::DetectionDone).unwrap();
    assert_eq!(
        w.board.providers["vendor"].catalog_status,
        CatalogStatus::Failed
    );
    w.accept(Event::Providers(vec![p.clone()])).unwrap();
    w.accept(Event::Catalog(Provider {
        catalog_status: CatalogStatus::Empty,
        ..p
    }))
    .unwrap();
    assert_eq!(
        w.board.providers["vendor"].catalog_status,
        CatalogStatus::Empty
    );
}

#[test]
fn r1_i4_duplicate_invocation_replays_first_success_and_error_across_reopen() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(tmp.path().join("data"));
    let mut w = open(&dir);
    w.change(|e| {
        for id in ["a", "b"] {
            e.board.tasks.insert(
                id.into(),
                Task {
                    id: id.into(),
                    root: id.into(),
                    depth: 1,
                    title: id.into(),
                    status: Status::Active,
                    ..Default::default()
                },
            );
        }
        Ok(())
    })
    .unwrap();
    let tool = "iwork_send_letter";
    let body = json!({"kind":"notice","title":"数据核对完毕","text":"核对结果没有差异。"});
    let one = w.invoke("a", "step-a", "1", tool, body.clone()).unwrap();
    let head = w.head;
    assert!(one["letter"].is_string());
    assert_eq!(
        w.invoke("a", "step-a", "1", tool, body.clone()),
        Ok(one.clone())
    );
    assert_eq!(w.head, head);
    let bad = w
        .invoke(
            "a",
            "step-a",
            "2",
            tool,
            json!({"kind":"notice","title":"缺正文"}),
        )
        .unwrap_err();
    assert_eq!(bad.code, Code::InvalidArgument);
    assert!(bad.message.contains("text"));
    assert_eq!(w.board.letters.len(), 1);
    let head = w.head;
    drop(w);

    let mut again = open(&dir);
    assert_eq!(
        again.invoke("a", "step-a", "1", tool, body.clone()),
        Ok(one.clone())
    );
    // 即使同请求编号随后带来了完整字段，也要重发上次的错误，不能再创建信件。
    assert_eq!(
        again.invoke("a", "step-a", "2", tool, body.clone()),
        Err(bad)
    );
    assert_eq!(again.head, head);
    assert_eq!(again.db.head().unwrap(), head);
    assert_eq!(again.board.letters.len(), 1);
    assert_eq!(
        again.board.letters[one["letter"].as_str().unwrap()].task,
        "a"
    );
    let history = again.db.history("a", 0, 20).unwrap();
    let mut errors = history.iter().filter(|(_, r)| r.message.role == "error");
    let failure = &errors
        .next()
        .expect("协作工具出错应记入本任务执行记录")
        .1
        .message;
    assert!(failure.text.contains("iwork_send_letter"));
    assert!(failure.text.contains("text"));
    assert!(!failure.text.contains("缺正文"));
    assert!(errors.next().is_none());
    assert!(again.db.history("b", 0, 20).unwrap().is_empty());
    let other = again.invoke("b", "step-b", "1", tool, body).unwrap();
    assert_ne!(other, one);
    assert_eq!(again.board.letters.len(), 2);
    assert_eq!(
        again.board.letters[other["letter"].as_str().unwrap()].task,
        "b"
    );
}

fn message_chunk(text: &str, source: &str, message: &str) -> Signal {
    Signal::Chunk {
        source: source.into(),
        message: message.into(),
        thought: false,
        text: text.into(),
    }
}

fn running(dir: &DataDir) -> Writer {
    let mut w = open(dir);
    w.runs.insert(
        "a".into(),
        Running {
            worker: "one".into(),
            vendor: "vendor".into(),
            cancel: CancellationToken::new(),
            idle: None,
        },
    );
    w
}

#[test]
fn ac33_a2_model_image_notice_is_local_not_an_acknowledgement_or_a_catalog_change() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(tmp.path().join("data"));
    let mut w = running(&dir);
    let input = Message {
        id: "file-input".into(),
        role: "user".into(),
        text: "核对测站".into(),
        files: vec![FileRef {
            name: "测站.png".into(),
            mime: "image/png".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    w.change(|e| {
        e.board.providers.insert(
            "vendor".into(),
            Provider {
                id: "vendor".into(),
                images: true,
                image_support_known: true,
                ..Default::default()
            },
        );
        e.board.tasks.insert(
            "a".into(),
            Task {
                id: "a".into(),
                status: Status::Active,
                vendor: "vendor".into(),
                session: "original".into(),
                inflight: vec![input.clone()],
                ..Default::default()
            },
        );
        for id in ["home", "other"] {
            e.board.ideas.insert(
                id.into(),
                Idea {
                    id: id.into(),
                    vendor: "vendor".into(),
                    original: input.clone(),
                    ..Default::default()
                },
            );
        }
        e.board.reception.current = "home".into();
        Ok(())
    })
    .unwrap();
    let (reply, mut result) = oneshot::channel();
    w.accept(Event::Signal {
        task: "a".into(),
        worker: "one".into(),
        signal: Signal::ImagesByPath,
        reply,
    })
    .unwrap();
    result.try_recv().unwrap().unwrap();
    w.signal(ORCHESTRATOR, "home-worker", Signal::ImagesByPath)
        .unwrap();
    drop(w);
    let restarted = open(&dir);
    assert!(restarted.board.ideas["home"].images_by_path);
    assert!(restarted.board.ideas["home"].reply.is_empty());
    assert!(!restarted.board.ideas["other"].images_by_path);
    assert!(restarted.board.providers["vendor"].images);
    let task = &restarted.board.tasks["a"];
    assert_eq!(task.inflight, [input]);
    assert!(task.pending.is_empty() && task.unconfirmed.is_empty());
    let history = restarted.db.history("a", 0, 10).unwrap();
    assert_eq!(history.len(), 1);
    let m = &history[0].1.message;
    assert_eq!(m.role, "system");
    assert!(m.text.contains("本机文件路径"));
    let state: String = rusqlite::Connection::open(dir.db_path())
        .unwrap()
        .query_row(
            "SELECT consumption FROM ade_outbox WHERE id='file-input'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(state, "unknown");
}

#[test]
fn r6_t13_plan_text_keeps_its_own_history_after_reopen() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(tmp.path().join("data"));
    let mut w = running(&dir);
    let plan = |source: &str, message: &str, text: &str| Signal::Plan {
        source: source.into(),
        message: message.into(),
        text: text.into(),
    };
    for signal in [
        plan("", "1", "已进入计划模式"),
        plan("", "2", "原生计划"),
        plan("child", "2", "另一个方案"),
        plan("", "2", "的第二段"),
        plan("", "3", "修订版"),
        plan("", "4", "已退出计划模式"),
        message_chunk("已完成", "", "4"),
    ] {
        w.signal("a", "one", signal).unwrap();
    }
    w.flush("a").unwrap();
    drop(w);
    let rows = open(&dir).db.history("a", 0, 20).unwrap();
    let lines: Vec<_> = rows
        .iter()
        .map(|(_, r)| (r.message.role.as_str(), r.message.text.as_str()))
        .collect();
    assert_eq!(
        lines,
        [
            ("plan", "已进入计划模式"),
            ("plan", "原生计划的第二段"),
            ("subagent_plan", "另一个方案"),
            ("plan", "修订版"),
            ("plan", "已退出计划模式"),
            ("agent", "已完成")
        ]
    );
}

#[test]
fn t13_r6_interleaved_child_tool_does_not_split_delivery_number() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(tmp.path().join("data"));
    let mut w = running(&dir);
    for signal in [
        message_chunk("交付编号 ABC", "", "part"),
        Signal::Tool("子代理计时".into()),
        message_chunk("DEFG", "", "part"),
        message_chunk("并行消息", "child", "part"),
        message_chunk("HI", "", "part"),
    ] {
        w.signal("a", "one", signal).unwrap();
    }
    w.flush("a").unwrap();
    drop(w);
    let reopened = open(&dir);
    let history = reopened.db.history("a", 0, 10).unwrap();
    let lines: Vec<_> = history
        .iter()
        .map(|(_, r)| (r.message.role.as_str(), r.message.text.as_str()))
        .collect();
    assert_eq!(
        lines,
        [
            ("agent", "交付编号 ABCDEFGHI"),
            ("tool", "子代理计时"),
            ("subagent", "并行消息")
        ]
    );
    assert!(reopened.db.checkpoints().unwrap().is_empty());
}

#[test]
fn v2_t13_adjacent_messages_and_sessions_keep_separate_identities() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(tmp.path().join("data"));
    let mut w = running(&dir);
    for (source, id, text) in [
        ("", "q", "主"),
        ("a", "q", "甲"),
        ("b", "q", "乙"),
        ("", "q", "句"),
        ("", "r", "后续"),
    ] {
        w.signal("a", "one", message_chunk(text, source, id))
            .unwrap();
    }
    w.flush("a").unwrap();
    let lines =
        w.db.history("a", 0, 10)
            .unwrap()
            .into_iter()
            .map(|(_, r)| r.message.text)
            .collect::<Vec<_>>();
    assert_eq!(lines, ["主句", "甲", "乙", "后续"]);
}

/// 热路径对照，单独跑并记录墙钟时间。没有时延门槛，不代替打包后的端到端帧时验收。
#[test]
#[ignore = "100,000 条写入，单独运行"]
fn v2_stream_cost() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(tmp.path().join("data"));
    let mut w = running(&dir);
    let start = Instant::now();
    for _ in 0..100_000 {
        w.signal("a", "one", message_chunk("分片", "", "same"))
            .unwrap();
    }
    w.flush("a").unwrap();
    let elapsed = start.elapsed();
    let rows = w.db.history("a", 0, 100).unwrap();
    assert_eq!(
        rows.iter()
            .map(|(_, r)| r.message.text.len())
            .sum::<usize>(),
        600_000
    );
    println!(
        "stream n=100000 elapsed_us={} records={}",
        elapsed.as_micros(),
        rows.len()
    );
}

#[test]
fn t13_untagged_text_never_joins_across_tools() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(tmp.path().join("data"));
    let mut w = running(&dir);
    for signal in [
        message_chunk("第一次", "", ""),
        message_chunk("结束", "", ""),
        Signal::Tool("执行".into()),
        message_chunk("第二次", "", ""),
    ] {
        w.signal("a", "one", signal).unwrap();
    }
    w.flush("a").unwrap();
    let records = w.db.history("a", 0, 10).unwrap();
    assert_eq!(records.len(), 3);
    assert_eq!(records[0].1.message.text, "第一次结束");
    assert_eq!(records[2].1.message.text, "第二次");
}

#[test]
fn r7_o5_composer_tracks_each_ideas_actual_model_and_retains_it_after_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(tmp.path().join("data"));
    let mut w = running(&dir);
    let run = w.runs.remove("a").unwrap();
    w.runs.insert(ORCHESTRATOR.into(), run);
    w.change(|e| {
        e.board.reception.current = "first".into();
        for id in ["first", "next"] {
            e.board.ideas.insert(
                id.into(),
                Idea {
                    id: id.into(),
                    vendor: "vendor".into(),
                    model: "choice".into(),
                    vendor_selected: true,
                    ..Default::default()
                },
            );
        }
        Ok(())
    })
    .unwrap();
    w.signal(
        ORCHESTRATOR,
        "one",
        Signal::Started {
            session: "s".into(),
            model: "reported".into(),
            models: vec![],
            efforts: vec![],
            images: false,
        },
    )
    .unwrap();
    assert_eq!(w.board.ideas["first"].actual_model, "reported");
    w.signal(
        ORCHESTRATOR,
        "one",
        Signal::Model {
            current: Some("effective".into()),
            models: None,
        },
    )
    .unwrap();
    drop(w);
    let w = open(&dir);
    assert_eq!(w.board.ideas["first"].actual_model, "effective");
    assert_eq!(w.board.ideas["first"].model, "choice");
    assert!(w.board.ideas["next"].actual_model.is_empty());
}

#[test]
fn r6_o5_generated_child_text_stays_out_of_the_home_reply() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(tmp.path().join("data"));
    let mut w = running(&dir);
    w.change(|e| {
        e.board.reception.current = "idea".into();
        e.board.ideas.insert(
            "idea".into(),
            Idea {
                id: "idea".into(),
                ..Default::default()
            },
        );
        Ok(())
    })
    .unwrap();
    for signal in [
        message_chunk("正文", "", "c"),
        message_chunk("内部步骤", "child", "c"),
        message_chunk("结束", "", "c"),
    ] {
        w.signal(ORCHESTRATOR, "one", signal).unwrap();
    }
    w.flush(ORCHESTRATOR).unwrap();
    assert_eq!(w.board.ideas["idea"].reply, "正文结束");
    assert_eq!(w.db.history("idea", 0, 10).unwrap().len(), 2);
}

#[test]
fn t13_v2_interleaved_pending_records_survive_checkpoints_exactly_once() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(tmp.path().join("data"));
    let mut w = running(&dir);
    for j in 0..=MAX_RECORDS {
        let source = format!("child-{j}");
        w.signal("a", "one", message_chunk(&source, &source, "part"))
            .unwrap();
    }
    assert_eq!(w.db.history("a", 0, 100).unwrap().len(), MAX_RECORDS);
    w.signal("a", "one", message_chunk("最后", "", "part"))
        .unwrap();
    for s in w.streams.values_mut().flatten() {
        s.checkpointed -= Duration::from_secs(1);
    }
    w.checkpoints().unwrap();
    assert_eq!(w.db.checkpoints().unwrap().len(), 2);
    drop(w);
    for _ in 0..2 {
        let mut next = open(&dir);
        next.recover().unwrap();
        assert!(next.db.checkpoints().unwrap().is_empty());
        let records = next.db.history("a", 0, 100).unwrap();
        assert_eq!(records.len(), MAX_RECORDS + 2);
        let texts = records
            .into_iter()
            .map(|(_, r)| r.message.text)
            .collect::<BTreeSet<_>>();
        assert_eq!(texts.len(), MAX_RECORDS + 2);
        assert!(texts.contains("最后"));
    }
}

#[test]
fn o7_home_markdown_keeps_message_boundaries_across_tools_and_reopen() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(tmp.path().join("data"));
    let mut w = open(&dir);
    w.change(|e| {
        e.board.reception.current = "query".into();
        e.board.ideas.insert(
            "query".into(),
            Idea {
                id: "query".into(),
                ..Default::default()
            },
        );
        Ok(())
    })
    .unwrap();
    for signal in [
        message_chunk("先看", "", "a"),
        message_chunk("任务。", "", "a"),
        Signal::Tool("查任务索引".into()),
        message_chunk("内部说明", "child", "b"),
    ] {
        w.signal(ORCHESTRATOR, "run", signal).unwrap();
    }
    w.flush(ORCHESTRATOR).unwrap();
    let table = "|名称|状态|\n|---|---|\n|北港|排队中|";
    for text in ["|名称|状态|\n", "|---|---|\n|北港|排队中|"] {
        w.signal(ORCHESTRATOR, "run", message_chunk(text, "", "b"))
            .unwrap();
        w.flush(ORCHESTRATOR).unwrap();
    }
    for signal in [
        message_chunk("以上。", "", ""),
        Signal::Tool("刷新".into()),
        message_chunk("完毕。", "", ""),
    ] {
        w.signal(ORCHESTRATOR, "run", signal).unwrap();
    }
    w.flush(ORCHESTRATOR).unwrap();
    drop(w);
    let reopened = open(&dir);
    let raw: String = reopened
        .db
        .history("query", 0, 30)
        .unwrap()
        .into_iter()
        .filter(|(_, r)| r.message.role == "agent")
        .map(|(_, r)| r.message.text)
        .collect();
    assert_eq!(raw, format!("先看任务。{table}以上。完毕。"));
    assert_eq!(
        reopened.board.ideas["query"].reply,
        format!("先看任务。\n\n{table}\n\n以上。\n\n完毕。")
    );
}

#[tokio::test]
async fn t13_a4_interjections_follow_visible_output_even_after_reopen() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(tmp.path().join("data"));
    let mut w = running(&dir);
    w.change(|e| {
        e.board.tasks.insert(
            "a".into(),
            Task {
                id: "a".into(),
                root: "a".into(),
                status: Status::Active,
                ..Default::default()
            },
        );
        Ok(())
    })
    .unwrap();
    w.signal("a", "one", message_chunk("开始", "", "m1"))
        .unwrap();
    w.signal("a", "one", Signal::Tool("工具运行中".into()))
        .unwrap();
    w.signal("b", "two", message_chunk("无关", "", "m2"))
        .unwrap();
    for stream in w.streams.values_mut().flatten() {
        stream.checkpointed = Instant::now() - Duration::from_secs(1);
    }
    w.checkpoints().unwrap();
    let insert = |w: &mut Writer, key: &str, text: &str| {
        w.transact(key, "user", |e| {
            e.interject("a", e.message("user", text, vec![]))?;
            Ok(Value::Null)
        })
    };
    assert!(insert(&mut w, "reject", "  ").is_err());
    assert_eq!(w.db.checkpoints().unwrap().len(), 3);
    insert(&mut w, "p", "插话甲").unwrap();
    insert(&mut w, "p", "插话甲").unwrap();
    insert(&mut w, "q", "插话乙").unwrap();
    let texts = |w: &Writer| {
        w.db.history("a", 0, 10)
            .unwrap()
            .into_iter()
            .map(|(_, row)| row.message.text)
            .collect::<Vec<_>>()
    };
    assert_eq!(texts(&w), ["开始", "工具运行中", "插话甲", "插话乙"]);
    assert_eq!(w.db.checkpoints().unwrap().len(), 1);
    assert_eq!(w.db.checkpoints().unwrap()[0].task, "b");
    w.signal("a", "one", message_chunk("接着执行", "", "m1"))
        .unwrap();
    w.change(|e| e.system("a", "答复")).unwrap();
    w.flush("a").unwrap();
    w.flush("b").unwrap();
    drop(w);
    let mut reopened = open(&dir);
    reopened.recover().unwrap();
    assert_eq!(
        texts(&reopened),
        ["开始", "工具运行中", "插话甲", "插话乙", "接着执行", "答复"]
    );
    assert_eq!(reopened.board.tasks["a"].pending.len(), 3);
    assert_eq!(reopened.db.history("b", 0, 5).unwrap().len(), 1);
    assert!(reopened.db.checkpoints().unwrap().is_empty());
}

// 真实写入、重开与调度入口，独立覆盖热连接状态。
fn active(w: &mut Writer, task: &str) {
    w.change(|e| {
        e.board.tasks.insert(task.into(),Task{
          id:task.into(), root:task.into(), title:task.into(), depth:1, status:Status::Active,
          session:format!("session-{task}"),attempt:"first".into(),vendor:"vendor".into(), ..Default::default()
        });
        e.send(task,json!({"kind":"confirm","title":"继续吗","situation":"准备完成","impact":"等待","question":"继续吗"}), vec![])?;
        Ok(())
    }).unwrap();
    w.runs.insert(
        task.into(),
        Running {
            worker: "first".into(),
            vendor: "vendor".into(),
            cancel: CancellationToken::new(),
            idle: None,
        },
    );
}

fn park(w: &mut Writer, task: &str) -> oneshot::Receiver<SessionRequest> {
    let (next, rx) = oneshot::channel();
    w.accept(Event::Idle {
        task: task.into(),
        worker: "first".into(),
        next,
    })
    .unwrap();
    rx
}

#[tokio::test]
async fn i5_r4_reply_uses_a_new_attempt_releases_a_slot_and_preserves_receipts() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(tmp.path().join("data"));
    let mut w = open(&dir);
    active(&mut w, "a");
    assert!(w.busy().contains("a"));
    let mut rx = park(&mut w, "a");
    assert_eq!(w.board.tasks["a"].status, Status::Blocked);
    assert!(w.board.tasks["a"].attempt.is_empty());
    assert!(!w.busy().contains("a"));
    let (reply, mut result) = oneshot::channel();
    let invoke = || Signal::Invoke {
        request: "same".into(),
        tool: "iwork_send_letter".into(),
        args: json!({"kind":"notice","title":"完成","text":"结果"}),
    };
    w.accept(Event::Signal {
        task: "a".into(),
        worker: "first".into(),
        signal: invoke(),
        reply,
    })
    .unwrap();
    assert_eq!(result.try_recv().unwrap().unwrap_err().code, Code::Conflict);
    let letter = w.board.letters.keys().next().unwrap().clone();
    let answer = Answer {
        action: "yes".into(),
        text: "用户确认继续".into(),
        ..Default::default()
    };
    w.change(|e| e.reply(&letter, answer.clone()).map(drop))
        .unwrap();
    assert_eq!(w.board.tasks["a"].status, Status::Queued);
    assert!(rx.try_recv().is_err());
    assert_eq!(next_work(&w.board, &w.busy()), Some(Work::Run("a".into())));
    w.change(|e| e.start("a").map(drop)).unwrap();
    let t = &w.board.tasks["a"];
    let attempt = t.attempt.clone();
    let req = SessionRequest {
        session: t.session.clone(),
        input: turn_input(t),
        ..Default::default()
    };
    assert!(w.offer("a", req).is_none());
    assert!(w.busy().contains("a"));
    let delivered = rx.try_recv().unwrap();
    assert_eq!(delivered.session, "session-a");
    assert!(delivered.input.contains("用户确认继续"));
    for _ in 0..2 {
        let (reply, mut result) = oneshot::channel();
        w.accept(Event::Signal {
            task: "a".into(),
            worker: "first".into(),
            signal: invoke(),
            reply,
        })
        .unwrap();
        result.try_recv().unwrap().unwrap();
    }
    assert!(
        w.db.receipt(&format!("mcp/{attempt}/same"))
            .unwrap()
            .is_some()
    );
    assert!(w.db.receipt("mcp/first/same").unwrap().is_none());
    assert_eq!(w.board.letters.len(), 2);
    drop(w);
    let mut again = open(&dir);
    assert_eq!(again.board.letters[&letter].answer, Some(answer.clone()));
    assert!(
        again
            .change(|e| e.reply(&letter, answer).map(drop))
            .is_err()
    );
}

#[tokio::test]
async fn r4_t10_only_two_idle_processes_and_cancellation_waits_for_exit() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(tmp.path().join("data"));
    let mut w = open(&dir);
    for task in ["a", "b", "c"] {
        active(&mut w, task);
    }
    let mut a = park(&mut w, "a");
    let _b = park(&mut w, "b");
    let mut c = park(&mut w, "c");
    assert!(matches!(
        c.try_recv(),
        Err(oneshot::error::TryRecvError::Closed)
    ));
    assert!(w.busy().contains("c"));
    assert!(matches!(
        a.try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    ));
    w.change(|e| e.cancel("a").map(drop)).unwrap();
    w.expire_idle(Instant::now());
    assert!(w.runs["a"].cancel.is_cancelled());
    assert!(w.busy().contains("a"));
    assert_eq!(w.board.tasks["a"].status, Status::Cancelling);
    w.accept(Event::Finished {
        task: "a".into(),
        worker: "first".into(),
        result: Ok(()),
    })
    .unwrap();
    assert_eq!(w.board.tasks["a"].status, Status::Cancelled);
    assert!(matches!(
        a.try_recv(),
        Err(oneshot::error::TryRecvError::Closed)
    ));
    assert!(!w.runs["b"].cancel.is_cancelled());
    w.expire_idle(Instant::now() + Duration::from_secs(121));
    assert!(w.runs["b"].cancel.is_cancelled());
    w.accept(Event::Finished {
        task: "b".into(),
        worker: "first".into(),
        result: Ok(()),
    })
    .unwrap();
    assert_eq!(w.board.tasks["b"].status, Status::Blocked);
    assert!(pending(&w.board, "b"));
    drop(w);
    let mut again = open(&dir);
    again.recover().unwrap();
    assert_eq!(again.board.tasks["b"].status, Status::Blocked);
    assert_eq!(
        again
            .board
            .letters
            .values()
            .filter(|l| l.task == "b")
            .count(),
        1
    );
}

#[tokio::test]
async fn i5_v2_idle_disconnect_never_finishes_a_second_turn_or_loses_input() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(tmp.path().join("data"));
    let mut w = open(&dir);
    active(&mut w, "a");
    let _rx = park(&mut w, "a");
    let head = w.head;
    w.accept(Event::Finished {
        task: "a".into(),
        worker: "first".into(),
        result: Err(Fault::unavailable("离线")),
    })
    .unwrap();
    assert_eq!(head, w.head);
    assert!(pending(&w.board, "a"));
    assert_eq!(w.board.tasks["a"].status, Status::Blocked);
    active(&mut w, "b");
    drop(park(&mut w, "b"));
    let req = SessionRequest {
        input: "仍须投递".into(),
        ..Default::default()
    };
    assert_eq!(w.offer("b", req).unwrap().input, "仍须投递");
}
