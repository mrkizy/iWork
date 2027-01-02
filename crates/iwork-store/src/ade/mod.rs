//! ADE 持久层。一个写者拥有连接，工作线程与订阅读者从不共享事务。
mod files;
mod migration;
mod preflight;
pub use preflight::{Incompatible, preflight};
mod projection;
pub use files::{CheckLog, Files};

use crate::data_dir::DataDir;
use iwork_domain::ade::*;
use iwork_ports::ade::{Commit, Journal, Receipt};
use iwork_proto::pb;
use prost::Message as _;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde_json::Value;
use std::path::Path;

type Db<T> = std::result::Result<T, DatabaseError>;
#[derive(thiserror::Error, Debug)]
enum DatabaseError {
    #[error("数据库错误，{0}")]
    Sql(#[from] rusqlite::Error),
    #[error("投影无法解码，{0}")]
    Json(#[from] serde_json::Error),
    #[error("无法解码事件，{0}")]
    Proto(#[from] prost::DecodeError),
    #[error("读写数据目录失败，{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Data(String),
}
impl From<DatabaseError> for Fault {
    fn from(error: DatabaseError) -> Self {
        Fault::internal(error.to_string())
    }
}

const HISTORY: &str =
    "SELECT seq,data FROM ade_records WHERE task=?1 AND seq<=?2 ORDER BY seq DESC LIMIT ?3";

/// 一次打开或翻页的结果。已封存的记录按序号升序，未封存的按首次到达顺序。
pub struct HistoryPage {
    pub records: Vec<(u64, Record)>,
    pub pending: Vec<Record>,
    pub more: bool,
}

pub struct TaskStore {
    db: Connection,
}
impl TaskStore {
    pub fn open(dir: &DataDir, now: Time, default_vendor: &str) -> Result<Self> {
        dir.ensure_layout()
            .map_err(|e| Fault::internal(e.to_string()))?;
        let mut db = Connection::open(dir.db_path()).map_err(DatabaseError::from)?;
        db.busy_timeout(std::time::Duration::from_secs(3))
            .map_err(DatabaseError::from)?;
        migration::install(&mut db, dir, now, default_vendor)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;",
        )
        .map_err(DatabaseError::from)?;
        Ok(Self { db })
    }
    pub fn read_only(path: &Path) -> Result<Self> {
        let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(DatabaseError::from)?;
        Ok(Self { db })
    }
    pub fn head(&self) -> Result<u64> {
        Ok(head(&self.db)?)
    }
    pub fn replay(&self, from: u64, to: u64, limit: usize) -> Result<Vec<pb::PersistedEvent>> {
        let mut stmt=self.db.prepare("SELECT seq,at,actor,payload FROM events WHERE stream_kind='ade' AND seq>?1 AND seq<=?2 ORDER BY seq LIMIT ?3").map_err(DatabaseError::from)?;
        let mut rows = stmt
            .query(params![integer(from)?, integer(to)?, integer(limit)?])
            .map_err(DatabaseError::from)?;
        let mut events = vec![];
        let mut size = 0;
        while let Some(row) = rows.next().map_err(DatabaseError::from)? {
            let ms: i64 = row.get(1).map_err(DatabaseError::from)?;
            let data: Vec<u8> = row.get(3).map_err(DatabaseError::from)?;
            size += data.len();
            events.push(pb::PersistedEvent {
                seq: number(row, 0).map_err(DatabaseError::from)?,
                at: Some(prost_types::Timestamp {
                    seconds: ms.div_euclid(1000),
                    nanos: (ms.rem_euclid(1000) * 1_000_000) as i32,
                }),
                actor: row.get(2).map_err(DatabaseError::from)?,
                event: Some(pb::DomainEvent::decode(data.as_slice()).map_err(DatabaseError::from)?),
            });
            if size >= 1024 * 1024 {
                break;
            }
        }
        Ok(events)
    }
    pub fn checkpoint(&self, record: &Record) -> Result<()> {
        let m = &record.message;
        self.db
            .execute(
                "INSERT INTO ade_checkpoints(task,id,role,body,at) VALUES(?1,?2,?3,?4,?5)
            ON CONFLICT(id) DO UPDATE SET body=excluded.body",
                params![record.task, m.id, m.role, m.text, m.at],
            )
            .map_err(DatabaseError::from)?;
        Ok(())
    }
    pub fn checkpoints(&self) -> Result<Vec<Record>> {
        read_checkpoints(&self.db, None)
    }

    /// 记录封存时检查点会在同一事务中被移除。两次查询如果看到不同版本，
    /// 提交可能刚好发生在中间，使正在打开的这一页暂时丢失最后一条消息。
    pub fn history_page(&mut self, id: &str, before: u64, limit: usize) -> Result<HistoryPage> {
        let tx = self.db.transaction().map_err(DatabaseError::from)?;
        let records = read_history(&tx, id, before, limit)?;
        let more = match records.first() {
            Some((first, _)) if *first > 1 => tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM ade_records WHERE task=?1 AND seq<?2)",
                    params![id, integer(*first)?],
                    |row| row.get(0),
                )
                .map_err(DatabaseError::from)?,
            _ => false,
        };
        let pending = if before == 0 {
            read_checkpoints(&tx, Some(id))?
        } else {
            Vec::new()
        };
        tx.commit().map_err(DatabaseError::from)?;
        Ok(HistoryPage {
            records,
            more,
            pending,
        })
    }

    pub fn search(&self, needle: &str) -> Result<Vec<Id>> {
        let mut stmt=self.db.prepare("SELECT DISTINCT task FROM ade_records WHERE instr(lower(json_extract(CAST(data AS TEXT),'$.message.text')), lower(?1))>0 ORDER BY task DESC").map_err(DatabaseError::from)?;
        Ok(stmt
            .query_map([needle], |r| r.get(0))
            .map_err(DatabaseError::from)?
            .collect::<rusqlite::Result<_>>()
            .map_err(DatabaseError::from)?)
    }
}

fn head(db: &Connection) -> Db<u64> {
    Ok(
        db.query_row("SELECT COALESCE(MAX(seq),0) FROM events", [], |row| {
            number(row, 0)
        })?,
    )
}
fn prior(db: &Connection, key: &str) -> Db<Option<Receipt>> {
    let row=db.query_row("SELECT c.first_seq,c.last_seq,r.response FROM commands c LEFT JOIN ade_results r USING(command_id) WHERE c.command_id=?1",
        [key],|r|Ok((number(r,0)?,number(r,1)?,r.get::<_,Option<Vec<u8>>>(2)?))).optional()?;
    row.map(|(first, last, bytes)| {
        Ok(Receipt {
            first,
            last,
            replayed: true,
            answer: if let Some(bytes) = bytes {
                serde_json::from_slice(&bytes)?
            } else {
                Value::Null
            },
        })
    })
    .transpose()
}

impl Journal for TaskStore {
    fn load(&self) -> Result<Board> {
        Ok(projection::load(&self.db)?)
    }
    fn receipt(&self, key: &str) -> Result<Option<Receipt>> {
        Ok(prior(&self.db, key)?)
    }
    fn commit(&mut self, change: Commit<'_>) -> Result<Receipt> {
        if change.key.is_empty() {
            return Err(Fault::invalid("缺少 command_id"));
        }
        let tx = self
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(DatabaseError::from)?;
        if let Some(done) = prior(&tx, change.key)? {
            return Ok(done);
        }
        let receipt = persist(&tx, change)?;
        tx.commit().map_err(DatabaseError::from)?;
        Ok(receipt)
    }
    fn history(&self, id: &str, before: u64, limit: usize) -> Result<Vec<(u64, Record)>> {
        read_history(&self.db, id, before, limit)
    }
}

fn read_checkpoints(db: &Connection, task: Option<&str>) -> Result<Vec<Record>> {
    // 单写线程按首次出现的顺序插入。后续 UPSERT 只更新正文，保留 rowid。
    // 同一毫秒的记录或系统时间回拨时，按时间与随机编号排序会破坏这一顺序。
    let mut stmt = db
        .prepare(
            "SELECT task,id,role,body,at FROM ade_checkpoints
             WHERE ?1 IS NULL OR task=?1 ORDER BY rowid",
        )
        .map_err(DatabaseError::from)?;
    let records = stmt
        .query_map([task], |row| {
            Ok(Record {
                task: row.get(0)?,
                message: Message {
                    id: row.get(1)?,
                    role: row.get(2)?,
                    text: row.get(3)?,
                    at: row.get(4)?,
                    files: vec![],
                },
            })
        })
        .map_err(DatabaseError::from)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(DatabaseError::from)?;
    Ok(records)
}

fn read_history(
    db: &Connection,
    id: &str,
    before: u64,
    limit: usize,
) -> Result<Vec<(u64, Record)>> {
    // 游标 0 表示最新一页。把分支留在 SQL 外，确保联合索引按 task 和 seq 定位。
    let upper = if before == 0 {
        i64::MAX
    } else {
        integer(before)? - 1
    };
    let mut stmt = db.prepare(HISTORY).map_err(DatabaseError::from)?;
    let mut rows = stmt
        .query(params![id, upper, integer(limit)?])
        .map_err(DatabaseError::from)?;
    let mut batch = Vec::new();
    let mut bytes = 0;
    while let Some(row) = rows.next().map_err(DatabaseError::from)? {
        let value: Vec<u8> = row.get(1).map_err(DatabaseError::from)?;
        bytes += value.len();
        batch.push((
            number(row, 0).map_err(DatabaseError::from)?,
            serde_json::from_slice(&value)?,
        ));
        if bytes >= 1024 * 1024 {
            break;
        }
    }
    batch.reverse();
    Ok(batch)
}

fn persist(tx: &Transaction<'_>, change: Commit<'_>) -> Db<Receipt> {
    let head = head(tx)?;
    let mut last = head;
    for patch in projection::changes(&change)? {
        last += 1;
        append(tx, &change, last, &patch)?;
        projection::apply(tx, last, &patch)?;
    }
    for r in change.records {
        last += 1;
        let patch = pb::AdeChanged {
            collection: "records".into(),
            id: r.message.id.clone(),
            value_json: serde_json::to_vec(r)?.into(),
            removed: false,
        };
        append(tx, &change, last, &patch)?;
        projection::apply(tx, last, &patch)?;
    }
    projection::outbox(tx, &change)?;
    let first = if last == head { head } else { head + 1 };
    tx.execute(
        "INSERT INTO commands(command_id,first_seq,last_seq,at) VALUES(?1,?2,?3,?4)",
        params![change.key, integer(first)?, integer(last)?, change.at],
    )?;
    tx.execute(
        "INSERT INTO ade_results(command_id,response) VALUES(?1,?2)",
        params![change.key, serde_json::to_vec(change.answer)?],
    )?;
    Ok(Receipt {
        first,
        last,
        answer: change.answer.clone(),
        replayed: false,
    })
}

fn append(tx: &Transaction<'_>, cmd: &Commit<'_>, seq: u64, patch: &pb::AdeChanged) -> Db<()> {
    let body = pb::DomainEvent {
        event: Some(pb::domain_event::Event::AdeChanged(patch.clone())),
    }
    .encode_to_vec();
    if body.len() > 3 * 1024 * 1024 {
        return Err(DatabaseError::Data("事件过大，请将大段内容改为附件".into()));
    }
    tx.execute("INSERT INTO events(seq,stream_kind,stream_id,type,payload,command_id,actor,at) VALUES(?1,'ade',?2,'ade_changed',?3,?4,?5,?6)",
        params![integer(seq)?,patch.id,body,cmd.key,cmd.actor,cmd.at])?;
    Ok(())
}

fn integer(value: impl TryInto<i64>) -> Db<i64> {
    value
        .try_into()
        .map_err(|_| DatabaseError::Data("整数超出数据库范围".into()))
}
fn number(row: &rusqlite::Row<'_>, column: usize) -> rusqlite::Result<u64> {
    let value: i64 = row.get(column)?;
    u64::try_from(value).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(column, value))
}

#[cfg(test)]
mod history_page_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a4_history_pages_seek_to_the_cursor_instead_of_rescanning_newer_rows() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        let plan: String = db
            .query_row(
                &format!("EXPLAIN QUERY PLAN {HISTORY}"),
                params!["task", 100, 10],
                |row| row.get(3),
            )
            .unwrap();
        assert!(plan.contains("seq<?") || plan.contains("seq<=?"), "{plan}");
    }
}
