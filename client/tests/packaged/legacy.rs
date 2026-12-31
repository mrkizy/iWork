//! 在基线 c25ae20 的独立副本中编译，使用原写线程、编码器和投影器生成升级输入。
mod support;
use iwork_domain::common::ArtifactArea;
use iwork_domain::event::*;
use iwork_domain::turn::TurnState;
use iwork_ports::store::StoragePort;
use std::path::PathBuf;
use support::*;

fn fixture() -> PathBuf {
    PathBuf::from(std::env::var_os("IWORK_LEGACY_FIXTURE").unwrap())
}

fn change(from: TurnState, to: TurnState) -> DomainEvent {
    TurnStateChanged {
        conversation_id: Some(cid(10)),
        turn_id: tid(20),
        from,
        to,
        reason: None,
    }
    .into()
}

#[test]
fn write_legacy_copy() {
    let root = fixture();
    assert!(root.join("MigrationLab/.git").is_dir());
    let env = Env::new();
    let store = env.open();
    let mut p = project(1);
    p.root_path = root.join("MigrationLab").canonicalize().unwrap();
    p.name = "MigrationLab".into();
    let mut request = cmd(
        1,
        vec![
            ProjectAdded { project: p }.into(),
            AssistantCreated {
                assistant: assistant(1, true),
            }
            .into(),
            ConversationCreated {
                conversation: project_conversation(10, 1),
            }
            .into(),
            ConversationCreated {
                conversation: dm(11, 1),
            }
            .into(),
            ConversationCreated {
                conversation: project_conversation(12, 1),
            }
            .into(),
            MessageAppended {
                message: user_message(
                    31,
                    10,
                    "请将我第二条消息里的编号写到本工作区的 result.txt，检查内容后提交成果。",
                ),
            }
            .into(),
            MessageAppended {
                message: user_message(32, 10, "编号是 MIGRATED-81342。"),
            }
            .into(),
            MessageAppended {
                message: user_message(33, 11, "只读资料 PRIVATE-13988，不能送给项目任务。"),
            }
            .into(),
            MessageAppended {
                message: user_message(34, 12, "已处理的旧事项 DONE-63451。"),
            }
            .into(),
            TurnQueued { turn: turn(20, 10) }.into(),
        ],
    );
    request.outbox = vec![outbox("runtime", b"retired")];
    block(store.commit(request)).unwrap();
    block(store.commit(cmd(2, vec![change(TurnState::Queued, TurnState::Running)]))).unwrap();
    block(store.commit(cmd(
        3,
        vec![
            change(TurnState::Running, TurnState::WaitingApproval),
            ApprovalRequested { approval: approval(42, 20, 10) }.into(),
            UserActionProposed { card: card(51, 20, 10) }.into(),
            AgentsMdDraftProposed {
                card_id: jid(60),
                project_id: pid(1),
                content_artifact: artifact(7, ArtifactArea::Artifacts),
            }
            .into(),
        ],
    )))
    .unwrap();
    store.close().unwrap();
    let orig = root.join("original");
    std::fs::create_dir(&orig).unwrap();
    let dest = orig.join("iwork.db");
    rusqlite::Connection::open(env.db())
        .unwrap()
        .execute("VACUUM INTO ?1", [dest.to_str().unwrap()])
        .unwrap();
    assert_eq!(scalar(&dest, "SELECT COUNT(*) FROM events"), 15);
    assert_eq!(scalar(&dest, "SELECT COUNT(*) FROM messages"), 4);
    assert_eq!(
        scalar(
            &dest,
            "SELECT COUNT(*) FROM agents_md_drafts WHERE decision IS NULL"
        ),
        1
    );
}

#[test]
fn reopen_rollback_copy() {
    let mut env = Env::new();
    let restored = fixture().join("rollback");
    assert!(restored.join("iwork.db").is_file());
    env.dir = iwork_store::DataDir::from_root(restored);
    let store = env.open();
    let expected = fixture().join("original/iwork.db");
    assert_eq!(dump_projections(&expected), dump_projections(&env.db()));
    assert_eq!(
        dump_table(&expected, "events", "seq"),
        dump_table(&env.db(), "events", "seq")
    );
    assert_eq!(
        scalar(
            &env.db(),
            "SELECT COUNT(*) FROM approvals WHERE state='pending'"
        ),
        1
    );
    store.close().unwrap();
}
