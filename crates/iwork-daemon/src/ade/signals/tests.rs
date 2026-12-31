//! 经产品写入路径核实同一 ACP 会话内的重复请求。用实际 SQLite，断开后重新读取回执。
use super::*;
use iwork_ipc::{
    peer::SelfIdentity,
    server::{Server, ServerConfig},
};
use iwork_store::DataDir;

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
        processing: Default::default(),
        detecting: false,
        detected: false,
    }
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
