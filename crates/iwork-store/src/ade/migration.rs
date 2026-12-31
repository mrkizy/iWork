//! 仅这里解码旧对话投影。旧事件永久只读，导入和迁移标记一次提交。
use super::*;
use pb::domain_event::Event;
use serde_json::json;
use std::fs;

pub(super) const VERSION: u32 = 3;
pub(super) fn has_schema(db: &Connection) -> Db<bool> {
    let existing: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='meta')",
        [],
        |r| r.get(0),
    )?;
    if !existing
        && db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema)", [], |r| {
            r.get::<_, bool>(0)
        })?
    {
        return Err(DatabaseError::Data("不是 iWork 数据库，拒绝写入".into()));
    }
    Ok(existing)
}
pub(super) fn install(
    db: &mut Connection,
    dir: &DataDir,
    now: Time,
    default_vendor: &str,
) -> Db<()> {
    let existing = has_schema(db)?;
    if existing {
        let read = |k: &str| {
            db.query_row("SELECT value FROM meta WHERE key=?1", [k], |r| {
                r.get::<_, String>(0)
            })
        };
        let protocol = read("protocol_major")?;
        let version = read("schema_version")?;
        if protocol != iwork_proto::PROTOCOL_MAJOR.to_string() {
            return Err(DatabaseError::Data(format!(
                "不兼容的数据库协议 {protocol}"
            )));
        }
        match version.parse().unwrap_or_default() {
            VERSION => return Ok(()),
            1 | 2 => {}
            _ => return Err(DatabaseError::Data(format!("不支持的数据库版本 {version}"))),
        }
        let backup = dir
            .backups()
            .join(format!("before-ade-{now}-{}.db", std::process::id()));
        db.execute("VACUUM INTO ?1", [backup.to_string_lossy().as_ref()])?;
        let snap =
            Connection::open_with_flags(&backup, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let check: String = snap.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
        if check != "ok" || head(&snap)? != head(db)? {
            return Err(DatabaseError::Data("升级备份不完整，未执行迁移".into()));
        }
    }
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    tx.execute_batch(include_str!("schema.sql"))?;
    let mut board = Board::default();
    board.settings.vendor = default_vendor.into();
    let mut records = vec![];
    if existing {
        import(&tx, dir, &mut board, &mut records, now)?;
        tx.execute_batch("UPDATE approvals SET state='voided',awaits_user=0,void_reason='turn_abandoned_after_interrupt' WHERE state='pending';
            UPDATE user_actions SET state_kind='voided' WHERE state_kind='pending';
            UPDATE agents_md_drafts SET decision='discard' WHERE decision IS NULL;
            UPDATE outbox SET state='cancelled' WHERE state IN ('queued','dispatched');")?;
    }
    persist(
        &tx,
        Commit {
            previous: &Board::default(),
            current: &board,
            records: &records,
            key: "ade:import:3",
            actor: "system",
            at: now,
            answer: &Value::Null,
        },
    )?;
    tx.execute(
        "INSERT OR REPLACE INTO meta(key,value) VALUES('schema_version',?1),('protocol_major',?2)",
        params![VERSION.to_string(), iwork_proto::PROTOCOL_MAJOR.to_string()],
    )?;
    tx.execute(
        "INSERT OR IGNORE INTO meta(key,value) VALUES('created_at',?1)",
        [now.to_string()],
    )?;
    tx.commit()?;
    Ok(())
}

fn decode(data: Vec<u8>) -> Db<Event> {
    pb::DomainEvent::decode(data.as_slice())?
        .event
        .ok_or_else(|| DatabaseError::Data("旧快照缺少事件，升级已回滚".into()))
}

#[expect(deprecated, reason = "只在迁移时读取旧版事件")]
fn import(
    tx: &Transaction<'_>,
    dir: &DataDir,
    b: &mut Board,
    records: &mut Vec<Record>,
    now: Time,
) -> Db<()> {
    let mut projects =
        tx.prepare("SELECT id,root_path,name,pinned,path_status,last_active_at FROM projects")?;
    let mut rows = projects.query([])?;
    while let Some(r) = rows.next()? {
        let id: String = r.get(0)?;
        let project = Project {
            id: id.clone(),
            path: r.get(1)?,
            name: r.get(2)?,
            pinned: r.get(3)?,
            missing: r.get::<_, String>(4)? == "missing",
            last_active: r.get::<_, Option<Time>>(5)?.unwrap_or_default(),
            ..Default::default()
        };
        b.projects.insert(id, project);
    }
    let mut stmt = tx.prepare(
        "SELECT c.id,c.kind,c.project_id,c.snapshot,c.updated_at,a.name
         FROM conversations c LEFT JOIN assistants a ON a.id=c.assistant_id
         WHERE c.state='active' ORDER BY c.updated_at,c.id",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        let id: String = r.get(0)?;
        let kind: String = r.get(1)?;
        let at: Time = r.get(4)?;
        let Event::ConversationCreated(pb::ConversationCreated {
            conversation: Some(c),
        }) = decode(r.get(3)?)?
        else {
            return Err(DatabaseError::Data(format!("对话 {id} 快照不是创建事件")));
        };
        // 基线标题是在客户端派生的。空标题不等于旧版显示的是空字符串。
        let title = if c.title.is_empty() {
            let private_name: Option<String> = r.get(5)?;
            private_name
                .filter(|name| kind == "assistant_dm" && !name.is_empty())
                .unwrap_or_else(|| "新对话".into())
        } else {
            c.title
        };
        let history = messages(tx, dir, &id)?;
        if kind == "assistant_dm" {
            b.archives.insert(id.clone(), Archive { id, title, at });
            records.extend(history);
            continue;
        }
        let project: Id = r.get(2)?;
        let first = history.iter().find(|r| r.message.role == "user");
        let original = first.map(|r| r.message.text.clone()).unwrap_or_default();
        let created = history.first().map_or(at, |r| r.message.at);
        let open:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM turns WHERE conversation_id=?1 AND state NOT IN ('completed','cancelled','failed'))",[&id],|r|r.get(0))?;
        let usage=tx.query_row("SELECT COALESCE(SUM(input_tokens),0),COALESCE(SUM(output_tokens),0),COALESCE(SUM(cache_read_tokens),0) FROM turn_usage WHERE conversation_id=?1",[&id],|r|{
            let (input,output,cached):(u64,u64,u64)=(number(r,0)?,number(r,1)?,number(r,2)?);
            Ok(Usage{input,output,cached,total:input+output+cached})
        })?;
        let task = Task {
            id: id.clone(),
            root: id.clone(),
            depth: 1,
            project,
            title,
            goal: original.clone(),
            original,
            write_code: true,
            conversation: id.clone(),
            creator: "migration".into(),
            created,
            queued_at: at,
            status: if open {
                Status::Blocked
            } else {
                Status::Completed
            },
            wait: open.then_some(Wait::Reply),
            ended: (!open).then_some(at),
            vendor: b.settings.vendor.clone(),
            migrated: true,
            usage,
            ..Default::default()
        };
        if open {
            let key = format!("resume-{id}");
            b.letters.insert(
                key.clone(),
                Letter {
                    id: key,
                    task: id.clone(),
                    kind: Kind::Resume,
                    title: "继续升级前未完成的任务？".into(),
                    body: json!({"text":"继续将在独立工作区开启新会话，带入已有对话摘要。"}),
                    files: vec![],
                    state: LetterState::Pending,
                    created: now,
                    read_at: None,
                    answer: None,
                    answered_at: None,
                    source: "migration".into(),
                },
            );
        }
        b.tasks.insert(id, task);
        records.extend(history);
    }
    Ok(())
}

#[expect(deprecated, reason = "只在迁移时读取旧版事件")]
fn messages(tx: &Transaction<'_>, dir: &DataDir, id: &str) -> Db<Vec<Record>> {
    let mut stmt=tx.prepare("SELECT m.id,m.author_kind,m.snapshot,m.created_at,c.text FROM messages m LEFT JOIN message_checkpoints c ON c.message_id=m.id WHERE m.conversation_id=?1 ORDER BY m.appended_seq")?;
    let mut rows = stmt.query([id])?;
    let mut records = vec![];
    while let Some(r) = rows.next()? {
        let Event::MessageAppended(pb::MessageAppended { message: Some(m) }) = decode(r.get(2)?)?
        else {
            return Err(DatabaseError::Data(format!("对话 {id} 存在异常消息快照")));
        };
        let mut files = vec![];
        for key in m.attachment_ids {
            let f=tx.query_row("SELECT sha256,name,mime,size FROM attachments WHERE id=?1 AND origin_kind!='credential_inline'",[&key],|row|
                Ok(FileRef{id:key.clone(),sha256:row.get(0)?,name:row.get(1)?,mime:row.get(2)?,size:number(row,3)?})).optional()?;
            if let Some(file) = f {
                files.push(file)
            }
        }
        let text = match m.body.and_then(|b| b.content) {
            Some(pb::message_body::Content::InlineText(text)) if !text.is_empty() => text,
            Some(pb::message_body::Content::Artifact(a))
                if a.area() == pb::ArtifactArea::Artifacts =>
            {
                let hash = a.sha256;
                if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(DatabaseError::Data("旧制品摘要错误".into()));
                }
                let path = dir
                    .root()
                    .join("artifacts/sha256")
                    .join(&hash[..2])
                    .join(&hash);
                let text = fs::read_to_string(path)?;
                if text.len() > 512 * 1024 {
                    let reference = Files(dir.root().into())
                        .put("message.txt", text.as_bytes())
                        .map_err(|e| DatabaseError::Data(e.message))?;
                    files.push(reference);
                    text.chars().take(4096).collect()
                } else {
                    text
                }
            }
            _ => r.get::<_, Option<String>>(4)?.unwrap_or_default(),
        };
        let role: String = r.get(1)?;
        records.push(Record {
            task: id.into(),
            message: Message {
                id: r.get(0)?,
                role: if role == "assistant" {
                    "agent".into()
                } else {
                    role
                },
                text,
                files,
                at: r.get(3)?,
            },
        });
    }
    Ok(records)
}
