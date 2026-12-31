//! 后台拿到独占锁之后、首次可写打开之前，拒绝外来库和不兼容的库。
//! 在副本上跑 SQLite，防止一次协议探测改变原库 WAL 的恢复点。
use super::*;
use std::path::PathBuf;

#[derive(Debug)]
pub struct Incompatible {
    pub database: u32,
    pub backup: PathBuf,
}
pub fn preflight(dir: &DataDir, now: Time) -> Result<Option<Incompatible>> {
    inspect(dir, now).map_err(Fault::from)
}

fn inspect(dir: &DataDir, now: Time) -> Db<Option<Incompatible>> {
    let path = dir.db_path();
    if !path.try_exists()? || path.metadata()?.len() == 0 {
        return Ok(None);
    }
    let copy = tempfile::Builder::new()
        .prefix("ade-probe-")
        .tempdir_in(dir.backups())?;
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut name = path.as_os_str().to_os_string();
        name.push(suffix);
        let target = copy.path().join(format!("probe.db{suffix}"));
        match std::fs::copy(name, target) {
            Ok(_) => {}
            Err(e) if !suffix.is_empty() && e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    let db = Connection::open(copy.path().join("probe.db"))?;
    if !migration::has_schema(&db)? {
        return Ok(None);
    }
    let protocol: String = db.query_row(
        "SELECT value FROM meta WHERE key='protocol_major'",
        [],
        |r| r.get(0),
    )?;
    let database = protocol
        .parse::<u32>()
        .map_err(|_| DatabaseError::Data("库中协议版本无效".into()))?;
    if database != iwork_proto::PROTOCOL_MAJOR {
        let backup = dir.backups().join(format!(
            "protocol-{database}-{now}-{}.db",
            std::process::id()
        ));
        db.execute("VACUUM INTO ?1", [backup.to_string_lossy().as_ref()])?;
        return Ok(Some(Incompatible { database, backup }));
    }
    let schema: String = db.query_row(
        "SELECT value FROM meta WHERE key='schema_version'",
        [],
        |r| r.get(0),
    )?;
    if schema.parse::<u32>().is_ok_and(|v| v > migration::VERSION) {
        return Err(DatabaseError::Data(format!(
            "数据库被更新的程序写过，版本 {schema}"
        )));
    }
    Ok(None)
}
