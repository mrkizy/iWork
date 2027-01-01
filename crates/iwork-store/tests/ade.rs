use iwork_domain::ade::*;
use iwork_ports::ade::{Commit, Journal};
use iwork_proto::pb::{self, domain_event::Event};
use iwork_store::ade::{Files, TaskStore};
use iwork_store::data_dir::DataDir;
use prost::Message as _;
use rusqlite::{Connection, params};
use serde_json::json;

#[expect(deprecated, reason = "验证历史协议帧的兼容性")]
fn baseline(dir: &DataDir) {
    dir.ensure_layout().unwrap();
    let db = Connection::open(dir.db_path()).unwrap();
    db.execute_batch(include_str!("../src/migrations/0001_initial.sql"))
        .unwrap();
    db.execute_batch("INSERT INTO meta VALUES('schema_version','2'),('protocol_major','1'),('created_at','1');
        INSERT INTO events VALUES(1,'system',NULL,'legacy',X'0011','legacy','user',1);
        INSERT INTO projects VALUES('p','/tmp/example','Demo',1,2,'ok','manual',X'',1);
        INSERT INTO assistants VALUES('a','old',1,1,X'',1);
        INSERT INTO turns VALUES('t','c','waiting_approval',1,NULL,NULL,X'',1);
        INSERT INTO approvals VALUES('a','t','c','pending',NULL,NULL,'not_reviewed',1,1,1,NULL,X'',1);
        INSERT INTO user_actions VALUES('old','t','c','pending',1,X'',1);
        INSERT INTO agents_md_drafts VALUES('draft','p','sha','artifacts',3,1,NULL,1);").unwrap();
    for (id, kind) in [
        ("c", "project"),
        ("done", "project"),
        ("dm", "assistant_dm"),
    ] {
        let snapshot = pb::DomainEvent {
            event: Some(Event::ConversationCreated(pb::ConversationCreated {
                conversation: Some(pb::Conversation {
                    id: id.into(),
                    title: "对话标题".into(),
                    ..Default::default()
                }),
            })),
        }
        .encode_to_vec();
        db.execute(
            "INSERT INTO conversations VALUES(?1,?2,'p',NULL,NULL,'active',0,0,NULL,5,?3,1)",
            params![id, kind, snapshot],
        )
        .unwrap();
        let m = pb::Message {
            body: Some(pb::MessageBody {
                content: Some(pb::message_body::Content::InlineText(" 用户\n原话 ".into())),
            }),
            ..Default::default()
        };
        let encoded = pb::DomainEvent {
            event: Some(Event::MessageAppended(pb::MessageAppended {
                message: Some(m),
            })),
        }
        .encode_to_vec();
        db.execute(
            "INSERT INTO messages VALUES(?1,?1,'user','sent',NULL,1,4,?2,1)",
            params![id, encoded],
        )
        .unwrap();
    }
    db.execute_batch(include_str!("../src/migrations/0002_turn_runs.sql"))
        .unwrap();
}

#[test]
fn migration_keeps_events_preserves_private_history_and_has_a_usable_backup() {
    let root = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(root.path().into());
    baseline(&dir);
    let store = TaskStore::open(&dir, 50, "a").unwrap();
    let b = store.load().unwrap();
    let head = store.head().unwrap();
    assert_eq!(b.tasks.len(), 2);
    assert_eq!(b.tasks["c"].original, " 用户\n原话 ");
    assert_eq!(b.tasks["c"].goal, b.tasks["c"].original);
    assert!(b.tasks["c"].workspace.path.is_empty());
    assert_eq!(b.tasks["c"].status, Status::Blocked);
    assert_eq!(b.tasks["done"].status, Status::Completed);
    assert_eq!(b.archives.len(), 1);
    assert_eq!(store.history("dm", 0, 20).unwrap().len(), 1);
    assert_eq!(b.letters.len(), 1);
    drop(store);
    let again = TaskStore::open(&dir, 60, "b").unwrap();
    assert_eq!(again.load().unwrap(), b);
    assert_eq!(again.head().unwrap(), head);
    let backups: Vec<_> = std::fs::read_dir(dir.backups()).unwrap().collect();
    assert_eq!(backups.len(), 1);
    let backup = Connection::open(backups.into_iter().next().unwrap().unwrap().path()).unwrap();
    let db = Connection::open(dir.db_path()).unwrap();
    let scalar =
        |d: &Connection, sql: &str| d.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap();
    assert_eq!(scalar(&backup, "SELECT state FROM approvals"), "pending");
    assert_eq!(scalar(&db, "SELECT state FROM approvals"), "voided");
    assert_eq!(scalar(&db, "SELECT state_kind FROM user_actions"), "voided");
    assert_eq!(
        scalar(&db, "SELECT decision FROM agents_md_drafts"),
        "discard"
    );
    assert_eq!(
        scalar(&db, "SELECT hex(payload) FROM events WHERE seq=1"),
        "0011"
    );
}

#[test]
fn failed_migration_rolls_back_the_whole_import() {
    let root = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(root.path().into());
    baseline(&dir);
    let db = Connection::open(dir.db_path()).unwrap();
    db.execute("UPDATE conversations SET snapshot=X'FF' WHERE id='dm'", [])
        .unwrap();
    assert!(TaskStore::open(&dir, 50, "a").is_err());
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM events", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        db.query_row("SELECT state FROM approvals", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "pending"
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM sqlite_master WHERE name='ade_projection'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
}

#[test]
fn a3_project_defaults_and_global_switch_commit_and_replay_together() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(tmp.path().to_owned());
    let mut store = TaskStore::open(&dir, 1, "a").unwrap();
    let empty = store.load().unwrap();
    let mut old = empty.clone();
    let p = Project {
        id: "p".into(),
        model: "old".into(),
        ..Default::default()
    };
    assert!(
        serde_json::to_value(&p)
            .unwrap()
            .get("model_vendor")
            .is_none()
    );
    old.projects.insert(p.id.clone(), p);
    let receipt = json!({});
    let saved = store
        .commit(Commit {
            key: "create",
            actor: "user",
            at: 2,
            previous: &empty,
            current: &old,
            answer: &receipt,
            records: &[],
        })
        .unwrap();
    let mut after = store.load().unwrap();
    assert_eq!(after, old);
    after
        .projects
        .get_mut("p")
        .unwrap()
        .remember_defaults_vendor("a");
    after.settings.vendor = "b".into();
    let switch = || Commit {
        key: "switch",
        actor: "user",
        at: 3,
        previous: &old,
        current: &after,
        answer: &receipt,
        records: &[],
    };
    let db = Connection::open(dir.db_path()).unwrap();
    db.execute_batch(
        "CREATE TRIGGER stop_switch BEFORE UPDATE ON ade_projection
        WHEN NEW.collection='settings' BEGIN SELECT RAISE(ABORT,'injected'); END;",
    )
    .unwrap();
    assert!(store.commit(switch()).is_err());
    drop(store);
    let mut store = TaskStore::open(&dir, 4, "b").unwrap();
    assert_eq!(store.load().unwrap(), old);
    assert_eq!(store.head().unwrap(), saved.last);
    assert!(store.receipt("switch").unwrap().is_none());
    db.execute_batch("DROP TRIGGER stop_switch").unwrap();
    let result = store.commit(switch()).unwrap();
    assert_eq!(result.last, saved.last + 2);
    drop(store);
    let mut store = TaskStore::open(&dir, 5, "a").unwrap();
    assert!(store.commit(switch()).unwrap().replayed);
    assert_eq!(store.load().unwrap(), after);
    let events = store.replay(saved.last, result.last, 3).unwrap();
    assert_eq!(events.len(), 2);
    let mut folded = old;
    for event in events {
        let Event::AdeChanged(change) = event.event.unwrap().event.unwrap() else {
            panic!()
        };
        match change.collection.as_str() {
            "projects" => {
                folded.projects.insert(
                    change.id,
                    serde_json::from_slice(&change.value_json).unwrap(),
                );
            }
            "settings" => folded.settings = serde_json::from_slice(&change.value_json).unwrap(),
            _ => panic!(),
        }
    }
    assert_eq!(folded, after);
    assert_eq!(
        folded.projects["p"].defaults_vendor(&folded.settings.vendor),
        "a"
    );
}

#[test]
fn i5_failed_write_is_atomic_and_duplicate_returns_same_receipt_after_reboot() {
    let root = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(root.path().into());
    let mut store = TaskStore::open(&dir, 5, "a").unwrap();
    let prior = store.load().unwrap();
    let mut after = prior.clone();
    let msg = Message {
        id: "message".into(),
        role: "system".into(),
        text: "reply".into(),
        ..Default::default()
    };
    after.tasks.insert(
        "t".into(),
        Task {
            id: "t".into(),
            pending: vec![msg.clone()],
            ..Default::default()
        },
    );
    let records = [Record {
        task: "t".into(),
        message: msg,
    }];
    let answer = json!({"id":"t"});
    let commit = || Commit {
        key: "command",
        actor: "user",
        at: 6,
        previous: &prior,
        current: &after,
        answer: &answer,
        records: &records,
    };
    let db = Connection::open(dir.db_path()).unwrap();
    db.execute_batch("CREATE TRIGGER fail BEFORE INSERT ON ade_outbox BEGIN SELECT RAISE(ABORT,'injected'); END;").unwrap();
    let start = store.head().unwrap();
    assert!(store.commit(commit()).is_err());
    assert_eq!(store.head().unwrap(), start);
    assert_eq!(store.load().unwrap(), prior);
    assert!(store.receipt("command").unwrap().is_none());
    db.execute_batch("DROP TRIGGER fail").unwrap();
    let first = store.commit(commit()).unwrap();
    assert_eq!(first.last, start + 2);
    drop(store);
    let mut again = TaskStore::open(&dir, 7, "a").unwrap();
    let duplicate = again.commit(commit()).unwrap();
    assert!(duplicate.replayed);
    assert_eq!(duplicate.answer, answer);
    assert_eq!(again.load().unwrap(), after);
    assert_eq!(again.head().unwrap(), first.last);
    assert_eq!(again.replay(start, first.last, 5).unwrap().len(), 2);
    assert_eq!(again.history("t", 0, 5).unwrap().len(), 1);
    assert_eq!(again.search("REPLY").unwrap(), vec!["t"]);
}

#[test]
fn i5_r4_returning_undispatched_input_never_marks_it_consumed_even_after_a_write_failure() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(tmp.path().join("data"));
    let mut store = TaskStore::open(&dir, 1, "test").unwrap();
    let start = store.load().unwrap();
    let mut sending = start.clone();
    sending.tasks.insert(
        "a".into(),
        Task {
            id: "a".into(),
            session: "previous".into(),
            attempt: "attempt".into(),
            status: Status::Active,
            inflight: vec![Message {
                id: "m".into(),
                role: "system".into(),
                text: "同意".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let answer = json!({});
    let commit = |key, before: &Board, after: &Board, store: &mut TaskStore| {
        store.commit(Commit {
            key,
            at: 3,
            actor: "system",
            previous: before,
            current: after,
            answer: &answer,
            records: &[],
        })
    };
    commit("preparing", &start, &sending, &mut store).unwrap();
    let db = Connection::open(dir.db_path()).unwrap();
    let state = || {
        db.query_row(
            "SELECT delivery || '/' || consumption FROM ade_outbox WHERE id='m'",
            [],
            |r| r.get::<_, String>(0),
        )
        .unwrap()
    };
    assert_eq!(state(), "dispatched/unknown");
    let mut deferred = sending.clone();
    let t = deferred.tasks.get_mut("a").unwrap();
    t.pending.append(&mut t.inflight);
    t.attempt.clear();
    t.failures = 1;
    let head = store.head().unwrap();
    db.execute_batch(
        "CREATE TRIGGER abort_return BEFORE UPDATE ON ade_outbox
        WHEN NEW.delivery='queued' BEGIN SELECT RAISE(ABORT,'injected'); END;",
    )
    .unwrap();
    assert!(commit("attachment-failed", &sending, &deferred, &mut store).is_err());
    drop(store);
    let mut store = TaskStore::open(&dir, 4, "test").unwrap();
    assert_eq!(store.load().unwrap(), sending);
    assert_eq!(store.head().unwrap(), head);
    assert_eq!(state(), "dispatched/unknown");
    db.execute_batch("DROP TRIGGER abort_return").unwrap();
    commit("attachment-failed", &sending, &deferred, &mut store).unwrap();
    assert_eq!(state(), "queued/unknown");
    assert_eq!(store.load().unwrap(), deferred);
    assert!(
        commit("attachment-failed", &sending, &deferred, &mut store)
            .unwrap()
            .replayed
    );
    assert_eq!(state(), "queued/unknown");
}

#[test]
fn a2_file_limit_is_inclusive_and_corruption_is_reported() {
    let root = tempfile::tempdir().unwrap();
    let files = Files(root.path().into());
    let data = vec![65; MAX_ATTACHMENT as usize + 1];
    assert!(files.put("over", &data).is_err());
    let f = files.put("at-limit", &data[1..]).unwrap();
    assert_eq!(files.read(&f).unwrap(), &data[1..]);
    std::fs::write(files.path(&f.sha256).unwrap(), b"corrupt").unwrap();
    assert!(files.read(&f).is_err());
    assert!(files.path("../escape").is_err());
}

#[test]
fn a4_history_cursor_is_exclusive_ordered_and_scoped_to_one_task() {
    let root = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(root.path().into());
    let mut db = TaskStore::open(&dir, 5, "a").unwrap();
    let b = db.load().unwrap();
    let records: Vec<_> = (0..21)
        .map(|i| Record {
            task: if i % 3 == 0 { "other" } else { "t" }.into(),
            message: Message {
                id: i.to_string(),
                ..Default::default()
            },
        })
        .collect();
    db.commit(Commit {
        key: "page",
        actor: "system",
        at: 9,
        previous: &b,
        current: &b,
        answer: &json!({}),
        records: &records,
    })
    .unwrap();
    let mut cursor = 0;
    let mut found = vec![];
    loop {
        let page = db.history("t", cursor, 4).unwrap();
        if page.is_empty() {
            break;
        }
        assert!(page.len() <= 4);
        assert!(page.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(cursor == 0 || page.last().unwrap().0 < cursor);
        cursor = page[0].0;
        found.extend(page.into_iter().rev().map(|(_, r)| r));
    }
    let expected: Vec<_> = records
        .into_iter()
        .rev()
        .filter(|r| r.task == "t")
        .collect();
    assert_eq!(found, expected);
    assert!(db.history("t", 1, 3).unwrap().is_empty());
    assert!(db.history("t", u64::MAX, 3).is_err());
    assert!(db.history("t", 0, 0).unwrap().is_empty());
}

#[test]
fn i5_outbox_never_equates_an_existing_session_with_a_delivery_receipt() {
    let root = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(root.path().into());
    let mut store = TaskStore::open(&dir, 5, "a").unwrap();
    let mut before = store.load().unwrap();
    let mut b = before.clone();
    let task = Task {
        id: "t".into(),
        session: "existing".into(),
        status: Status::Active,
        attempt: "round".into(),
        inflight: vec![Message {
            id: "m".into(),
            text: "第一条".into(),
            ..Default::default()
        }],
        pending: vec![Message {
            id: "next".into(),
            text: "稍后的答复".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    b.tasks.insert("t".into(), task);
    let mut save = |key: &str, after: &Board| {
        store
            .commit(Commit {
                key,
                actor: "system",
                at: 5,
                previous: &before,
                current: after,
                answer: &json!({}),
                records: &[],
            })
            .unwrap();
        before.clone_from(after);
    };
    save("sent", &b);
    let db = Connection::open(dir.db_path()).unwrap();
    let states = |id: &str| -> String {
        db.query_row(
            "SELECT delivery || '/' || consumption FROM ade_outbox WHERE id=?1",
            [id],
            |row| row.get(0),
        )
        .unwrap()
    };
    assert_eq!(states("m"), "dispatched/unknown");
    assert_eq!(states("next"), "queued/unknown");
    let t = b.tasks.get_mut("t").unwrap();
    t.status = Status::Blocked;
    t.wait = Some(Wait::Reply);
    t.unconfirmed.append(&mut t.inflight);
    t.attempt.clear();
    save("interrupted", &b);
    assert_eq!(states("m"), "dispatched/unknown");
    let t = b.tasks.get_mut("t").unwrap();
    t.status = Status::Active;
    t.wait = None;
    t.attempt = "second".into();
    t.inflight.append(&mut t.pending);
    save("resume", &b);
    let t = b.tasks.get_mut("t").unwrap();
    t.unconfirmed.clear();
    t.inflight.clear();
    save("observed", &b);
    assert_eq!(states("m"), "dispatched/unknown");
    assert_eq!(states("next"), "accepted_by_runtime/evidenced_consumed");
    drop(store);
    let reopened = TaskStore::open(&dir, 7, "a").unwrap();
    assert_eq!(reopened.load().unwrap(), b);
}

#[expect(deprecated, reason = "验证历史协议帧的兼容性")]
#[test]
fn a4_legacy_untitled_uses_the_original_display_title_including_private_names() {
    let root = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(root.path().into());
    baseline(&dir);
    let db = Connection::open(dir.db_path()).unwrap();
    let legacy = pb::DomainEvent {
        event: Some(Event::ConversationCreated(pb::ConversationCreated {
            conversation: Some(pb::Conversation::default()),
        })),
    }
    .encode_to_vec();
    db.execute(
        "UPDATE conversations SET snapshot=?1 WHERE id IN ('dm','c')",
        [legacy],
    )
    .unwrap();
    db.execute(
        "UPDATE conversations SET assistant_id='a',project_id=NULL WHERE id='dm'",
        [],
    )
    .unwrap();
    drop(db);
    let b = TaskStore::open(&dir, 100, "a").unwrap().load().unwrap();
    assert_eq!(b.tasks["c"].title, "新对话");
    assert_eq!(b.tasks["done"].title, "对话标题");
    assert_eq!(b.archives["dm"].title, "old");
}

#[test]
fn t13_checkpoint_order_matches_first_output_even_when_timestamps_tie() {
    let root = tempfile::tempdir().unwrap();
    let dir = DataDir::from_root(root.path().into());
    let db = TaskStore::open(&dir, 5, "a").unwrap();
    for (id, text, at) in [
        ("z", "先", 31),
        ("a", "次", 31),
        ("b", "再", 29),
        ("z", "先写完", 31),
    ] {
        db.checkpoint(&Record {
            task: "t".into(),
            message: Message {
                id: id.into(),
                at,
                role: "agent".into(),
                text: text.into(),
                ..Default::default()
            },
        })
        .unwrap();
    }
    drop(db);
    let db = TaskStore::open(&dir, 6, "a").unwrap();
    let texts: Vec<_> = db
        .checkpoints()
        .unwrap()
        .into_iter()
        .map(|r| r.message.text)
        .collect();
    assert_eq!(texts, ["先写完", "次", "再"]);
}
