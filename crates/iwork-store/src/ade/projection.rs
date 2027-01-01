use super::*;
use serde::Serialize;

pub(super) fn load(db: &Connection) -> Db<Board> {
    let mut board = Board::default();
    let mut stmt = db.prepare("SELECT collection,id,value FROM ade_projection")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(0)?;
        let id: String = row.get(1)?;
        let data: Vec<u8> = row.get(2)?;
        macro_rules! put {
            ($map:ident) => {{
                board.$map.insert(id, serde_json::from_slice(&data)?);
            }};
        }
        match name.as_str() {
            "projects" => put!(projects),
            "providers" => put!(providers),
            "tasks" => put!(tasks),
            "letters" => put!(letters),
            "deliveries" => put!(deliveries),
            "ideas" => put!(ideas),
            "archives" => put!(archives),
            "settings" => board.settings = serde_json::from_slice(&data)?,
            "reception" => board.reception = serde_json::from_slice(&data)?,
            _ => {
                return Err(DatabaseError::Data(format!(
                    "投影类型 {name} 未登记，请升级应用"
                )));
            }
        }
    }
    Ok(board)
}

fn row<T: Serialize>(collection: &str, id: &str, data: Option<&T>) -> Db<pb::AdeChanged> {
    Ok(pb::AdeChanged {
        collection: collection.into(),
        id: id.into(),
        removed: data.is_none(),
        value_json: data
            .map(serde_json::to_vec)
            .transpose()?
            .unwrap_or_default()
            .into(),
    })
}

fn delta<T: Serialize + PartialEq>(
    list: &mut Vec<pb::AdeChanged>,
    collection: &str,
    old: &Map<T>,
    new: &Map<T>,
) -> Db<()> {
    for (id, value) in new {
        if old.get(id) != Some(value) {
            list.push(row(collection, id, Some(value))?)
        }
    }
    for id in old.keys().filter(|key| !new.contains_key(*key)) {
        list.push(row::<T>(collection, id, None)?)
    }
    Ok(())
}

pub(super) fn changes(c: &Commit<'_>) -> Db<Vec<pb::AdeChanged>> {
    let mut result = vec![];
    let (a, b) = (c.previous, c.current);
    macro_rules! maps{
        ($($k:ident),+)=>{$(delta(&mut result,stringify!($k),&a.$k,&b.$k)?;)+}
    }
    maps!(
        projects, providers, tasks, letters, deliveries, ideas, archives
    );
    if a.settings != b.settings {
        result.push(row("settings", "global", Some(&b.settings))?)
    }
    if a.reception != b.reception {
        result.push(row("reception", "global", Some(&b.reception))?)
    }
    Ok(result)
}

pub(super) fn apply(tx: &Transaction<'_>, seq: u64, p: &pb::AdeChanged) -> Db<()> {
    if p.collection == "records" {
        let r: Record = serde_json::from_slice(&p.value_json)?;
        tx.execute(
            "INSERT INTO ade_records(seq,task,message,data) VALUES(?1,?2,?3,?4)",
            params![integer(seq)?, r.task, p.id, p.value_json.as_ref()],
        )?;
        tx.execute("DELETE FROM ade_checkpoints WHERE id=?1", [&p.id])?;
    } else if p.removed {
        tx.execute(
            "DELETE FROM ade_projection WHERE collection=?1 AND id=?2",
            params![p.collection, p.id],
        )?;
        if p.collection == "tasks" {
            tx.execute("DELETE FROM ade_records WHERE task=?1", [&p.id])?;
            tx.execute("DELETE FROM ade_outbox WHERE task=?1", [&p.id])?;
        }
    } else {
        tx.execute(
            "INSERT INTO ade_projection(collection,id,value,seq) VALUES(?1,?2,?3,?4)
            ON CONFLICT(collection,id) DO UPDATE SET value=excluded.value,seq=excluded.seq",
            params![p.collection, p.id, p.value_json.as_ref(), integer(seq)?],
        )?;
    }
    Ok(())
}

pub(super) fn outbox(tx: &Transaction<'_>, c: &Commit<'_>) -> Db<()> {
    for (id, t) in &c.current.tasks {
        let previous = c.previous.tasks.get(id);
        if previous == Some(t) {
            continue;
        }
        if t.status == Status::Cancelled {
            tx.execute("UPDATE ade_outbox SET delivery='cancelled', updated_at=?1 WHERE task=?2 AND delivery IN ('queued','dispatched')",params![c.at,id])?;
            continue;
        }
        if let Some(old) = previous {
            for msg in old
                .inflight
                .iter()
                .filter(|m| !t.inflight.iter().any(|next| next.id == m.id))
            {
                if t.unconfirmed
                    .iter()
                    .chain(&t.pending)
                    .any(|m| m.id == msg.id)
                {
                    // 连接中断时保留投递状态。准备失败退回待发时由下方更新进度。两者都没有消费证据。
                    continue;
                }
                tx.execute(
                    "UPDATE ade_outbox SET delivery='accepted_by_runtime',consumption='evidenced_consumed',updated_at=?1 WHERE id=?2",
                    params![c.at, msg.id],
                )?;
            }
        }
        let sent = if t.status == Status::Failed {
            "failed"
        } else {
            "dispatched"
        };
        for (list, state) in [(&t.pending, "queued"), (&t.inflight, sent)] {
            for m in list {
                tx.execute("INSERT INTO ade_outbox(id,task,data,delivery,consumption,updated_at) VALUES(?1,?2,?3,?4,'unknown',?5)
                    ON CONFLICT(id) DO UPDATE SET delivery=excluded.delivery,updated_at=excluded.updated_at",
                    params![m.id,id,serde_json::to_vec(m)?,state,c.at])?;
            }
        }
    }
    Ok(())
}
