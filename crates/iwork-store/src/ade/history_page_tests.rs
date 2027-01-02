use super::*;
use rusqlite::hooks::{AuthAction, AuthContext, Authorization};

fn message(task: &str, id: &str, body: &str) -> Record {
    Record {
        task: task.into(),
        message: Message {
            id: id.into(),
            text: body.into(),
            role: "agent".into(),
            ..Default::default()
        },
    }
}

fn seal(store: &mut TaskStore, records: &[Record]) -> Result<()> {
    let board = store.load()?;
    store.commit(Commit {
        key: "seal",
        actor: "system",
        at: 9,
        previous: &board,
        current: &board,
        answer: &Value::Null,
        records,
    })?;
    Ok(())
}

#[test]
fn a4_reading_across_a_commit_sees_the_pending_or_the_sealed_message_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = DataDir::from_root(dir.path().into());
    let writer = TaskStore::open(&root, 5, "a").unwrap();
    writer.checkpoint(&message("t", "m", "正在输出")).unwrap();
    let mut reader = TaskStore::read_only(&root.db_path()).unwrap();
    // 在第一页已读完、检查点查询刚要执行时，让独立的写连接封存。
    // 第二次查询必须还能看到旧检查点。下一次打开则只能看到原子提交的正文。
    let mut writer = Some(writer);
    let (tx, rx) = std::sync::mpsc::channel();
    reader
        .db
        .authorizer(Some(move |ctx: AuthContext<'_>| {
            if matches!(
                ctx.action,
                AuthAction::Read {
                    table_name: "ade_checkpoints",
                    ..
                }
            ) && let Some(mut w) = writer.take()
                && tx
                    .send(seal(&mut w, &[message("t", "m", "完整输出")]))
                    .is_err()
            {
                return Authorization::Deny;
            }
            Authorization::Allow
        }))
        .unwrap();
    let before = reader.history_page("t", 0, 10).unwrap();
    rx.try_recv().unwrap().unwrap();
    assert!(before.records.is_empty());
    assert_eq!(before.pending, [message("t", "m", "正在输出")]);
    assert!(!before.more);
    let after = reader.history_page("t", 0, 10).unwrap();
    assert!(after.pending.is_empty() && !after.more);
    assert_eq!(after.records.len(), 1);
    assert!(after.records[0].0 > 0);
    assert_eq!(after.records[0].1, message("t", "m", "完整输出"));
}

#[test]
fn a4_history_keeps_arrival_order_and_reads_only_the_requested_task() {
    let dir = tempfile::tempdir().unwrap();
    let root = DataDir::from_root(dir.path().into());
    let mut writer = TaskStore::open(&root, 5, "a").unwrap();
    seal(
        &mut writer,
        &[
            message("other", "ignored", "其他"),
            message("t", "first", "已存"),
            message("t", "second", "最近"),
        ],
    )
    .unwrap();
    for record in [
        message("t", "z", "开"),
        message("other", "o", "无关"),
        message("t", "a", "后"),
        message("t", "z", "开头"),
    ] {
        writer.checkpoint(&record).unwrap();
    }
    // 定向注入其他任务的错误。不能丢弃本任务的数据，恢复时也不能静默跳过错误。
    writer
        .db
        .execute(
            "UPDATE ade_checkpoints SET body=CAST(x'ff' AS TEXT) WHERE task='other'",
            [],
        )
        .unwrap();
    let mut reader = TaskStore::read_only(&root.db_path()).unwrap();
    assert!(reader.checkpoints().is_err());
    assert!(reader.history_page("other", 0, 1).is_err());
    let page = reader.history_page("t", 0, 1).unwrap();
    assert_eq!(
        page.pending,
        [message("t", "z", "开头"), message("t", "a", "后")]
    );
    assert!(page.more);
    assert_eq!(page.records.len(), 1);
    assert_eq!(page.records[0].1.message.id, "second");
    let older = reader.history_page("t", page.records[0].0, 1).unwrap();
    assert_eq!(older.records.len(), 1);
    assert_eq!(older.records[0].1.message.id, "first");
    assert!(!older.more && older.pending.is_empty());
    assert!(reader.history_page("t", u64::MAX, 1).is_err());
    assert!(reader.db.is_autocommit());
}

#[test]
fn a4_more_is_a_cursor_check_and_does_not_decode_the_next_page() {
    let dir = tempfile::tempdir().unwrap();
    let root = DataDir::from_root(dir.path().into());
    let mut db = TaskStore::open(&root, 5, "a").unwrap();
    seal(
        &mut db,
        &[message("t", "old", "先"), message("t", "new", "后")],
    )
    .unwrap();
    db.db
        .execute("UPDATE ade_records SET data=x'ff' WHERE message='old'", [])
        .unwrap();
    let page = db.history_page("t", 0, 1).unwrap();
    assert!(page.more);
    assert_eq!(page.records[0].1.message.id, "new");
    assert!(db.history_page("t", page.records[0].0, 1).is_err());
    assert!(db.db.is_autocommit());
}

#[test]
fn a4_byte_limited_pages_advance_without_dropping_or_repeating_a_record() {
    let dir = tempfile::tempdir().unwrap();
    let root = DataDir::from_root(dir.path().into());
    let mut db = TaskStore::open(&root, 5, "a").unwrap();
    let large = "文".repeat(190_000);
    let rows = [
        message("t", "1", "开头"),
        message("t", "2", &large),
        message("t", "3", &large),
    ];
    seal(&mut db, &rows).unwrap();
    let latest = db.history_page("t", 0, 100).unwrap();
    assert!(latest.more);
    assert_eq!(latest.records.len(), 2);
    assert_eq!(latest.records[0].1.message.id, "2");
    assert_eq!(latest.records[1].1.message.id, "3");
    let first = db.history_page("t", latest.records[0].0, 100).unwrap();
    assert!(!first.more);
    assert_eq!(first.records.len(), 1);
    assert_eq!(first.records[0].1.message.id, "1");
}
