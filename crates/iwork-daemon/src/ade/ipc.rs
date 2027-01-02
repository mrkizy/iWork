//! 认证连接只接受用户操作。MCP 在独立的会话管道上处理。
use super::*;
use iwork_app::ade::count_to_cancel;
use iwork_ipc::server::{
    ChunkRefused, ConnectionContext, EventSource, ReplayPage, RequestHandler, SourceError,
};
use std::sync::Mutex;
mod download;
const PAGE_BYTES: usize = 1024 * 1024;

#[derive(Default)]
struct Upload {
    id: Id,
    data: Vec<u8>,
    complete: bool,
}
impl Upload {
    fn append(&mut self, c: pb::Chunk) -> Result<()> {
        if c.offset == 0 && self.id.is_empty() {
            self.id.clone_from(&c.upload_id);
        }
        if self.complete || c.upload_id != self.id || c.offset != self.data.len() as u64 {
            return Err(Fault::conflict("附件分片顺序不正确"));
        }
        if c.offset + c.data.len() as u64 > MAX_ATTACHMENT {
            return Err(Fault::invalid("单个附件不得超过 20 MB"));
        }
        self.data.extend_from_slice(&c.data);
        self.complete = c.last;
        Ok(())
    }
}
pub(super) struct Handler {
    addr: Address,
    uploads: Mutex<BTreeMap<u64, Upload>>,
    downloads: download::Downloads,
}
fn protocol(f: Fault) -> pb::Error {
    use pb::ErrorCode as E;
    let code = match f.code {
        Code::InvalidArgument => E::InvalidArgument,
        Code::NotFound => E::NotFound,
        Code::Unavailable => E::Unavailable,
        Code::Conflict => E::Conflict,
        Code::Cancelled => E::Cancelled,
        Code::Internal => E::Internal,
    };
    let mut reply = pb::Error {
        code: code as i32,
        message: f.message,
        retryable: f.retryable,
        ..Default::default()
    };
    if !f.details.is_empty() {
        reply.details.insert("reason".into(), f.details);
    }
    reply
}
fn result(seq: u64, data: Vec<u8>, more: bool) -> pb::QueryResult {
    pb::QueryResult {
        seq,
        kind: Some(pb::query_result::Kind::Ade(pb::AdeResult {
            data: data.into(),
            more,
        })),
    }
}
fn frame(seq: u64, data: &[u8], before: u64) -> Result<pb::QueryResult> {
    let start = usize::try_from(before).map_err(error)?;
    if start > data.len() {
        return Err(Fault::invalid("偏移量越界"));
    }
    let end = (start + PAGE_BYTES).min(data.len());
    Ok(result(seq, data[start..end].to_vec(), end < data.len()))
}

impl Handler {
    pub(super) fn new(addr: Address) -> Self {
        Self {
            addr,
            uploads: Mutex::default(),
            downloads: download::Downloads::default(),
        }
    }
    async fn request(
        &self,
        ctx: &ConnectionContext,
        req: pb::Request,
    ) -> Result<pb::response::Body> {
        use pb::request::Body::*;
        match req.body {
            Some(Command(pb::Command {
                command_id: key,
                kind: Some(pb::command::Kind::Ade(c)),
            })) => {
                if key.parse::<ulid::Ulid>().is_err() {
                    return Err(Fault::invalid("无效的 command_id"));
                }
                let mut args: Value = serde_json::from_slice(&c.arguments_json)?;
                let refs = args
                    .as_object_mut()
                    .ok_or_else(|| Fault::invalid("参数应为对象"))?
                    .remove("files");
                let files: Vec<FileRef> = refs
                    .map(serde_json::from_value)
                    .transpose()?
                    .unwrap_or_default();
                if !files.is_empty() {
                    let store = self.addr.files.clone();
                    let check = files.clone();
                    tokio::task::spawn_blocking(move || -> Result<()> {
                        for f in check {
                            store.read(&f)?;
                        }
                        Ok(())
                    })
                    .await
                    .map_err(error)??;
                }
                let (reply, rx) = oneshot::channel();
                self.addr
                    .post(Event::Command {
                        key,
                        op: c.operation,
                        args,
                        files,
                        reply,
                    })
                    .await?;
                let r = rx.await.map_err(|_| offline())??;
                Ok(pb::response::Body::Accepted(pb::CommandAccepted {
                    first_seq: r.first,
                    last_seq: r.last,
                    replayed: r.replayed,
                }))
            }
            Some(Query(pb::Query {
                kind: Some(pb::query::Kind::Ade(q)),
                ..
            })) => {
                if q.operation == "file" {
                    let value = self
                        .downloads
                        .read(&self.addr, ctx.connection_id, q)
                        .await?;
                    return Ok(pb::response::Body::Result(value));
                }
                let addr = self.addr.clone();
                let upload = if q.operation == "upload" {
                    self.uploads
                        .lock()
                        .map_err(|_| offline())?
                        .remove(&ctx.connection_id)
                } else {
                    None
                };
                let value = tokio::task::spawn_blocking(move || addr.query(q, upload))
                    .await
                    .map_err(error)??;
                Ok(pb::response::Body::Result(value))
            }
            _ => Err(Fault::unavailable("此版本不再支持该请求")),
        }
    }
}

impl RequestHandler for Handler {
    async fn handle(&self, ctx: &ConnectionContext, req: pb::Request) -> pb::Response {
        let request_id = req.request_id;
        let body = self
            .request(ctx, req)
            .await
            .unwrap_or_else(|e| pb::response::Body::Error(protocol(e)));
        pb::Response {
            request_id,
            body: Some(body),
        }
    }
    async fn chunk(
        &self,
        ctx: &ConnectionContext,
        chunk: pb::Chunk,
    ) -> std::result::Result<(), ChunkRefused> {
        let fault = |f| ChunkRefused(protocol(f));
        self.uploads
            .lock()
            .map_err(|_| fault(offline()))?
            .entry(ctx.connection_id)
            .or_default()
            .append(chunk)
            .map_err(fault)
    }
    async fn connection_closed(&self, ctx: &ConnectionContext) {
        self.downloads.close(ctx.connection_id);
        if let Ok(mut up) = self.uploads.lock() {
            up.remove(&ctx.connection_id);
        }
    }
}

impl Address {
    fn query(&self, q: pb::AdeQuery, upload: Option<Upload>) -> Result<pb::QueryResult> {
        let (seq, b) = self.latest()?;
        let id = &q.id;
        let bytes = match q.operation.as_str() {
            "board" => return frame(seq, &serde_json::to_vec(b.as_ref())?, q.before),
            "defaults" => serde_json::to_vec(
                &json!({"prompt":DEFAULT_PROMPT,"projects":self.root.join("projects")}),
            )?,
            "count_cancel" => serde_json::to_vec(&count_to_cancel(&b, id))?,
            "project_files" => serde_json::to_vec(&project::detected_files(
                &b,
                id,
                &iwork_host::project_files::FsProjectDirectories,
            )?)?,
            "history" => {
                if !b.tasks.contains_key(id) && !b.archives.contains_key(id) {
                    return Err(Fault::missing("记录不存在"));
                }
                let limit = if q.limit == 0 {
                    100
                } else {
                    q.limit.min(500) as usize
                };
                let page = TaskStore::read_only(&self.path)?.history_page(id, q.before, limit)?;
                let items = page
                    .records
                    .into_iter()
                    .chain(page.pending.into_iter().map(|r| (0, r)))
                    .map(|(seq, r)| json!({"seq":seq,"message":r.message}))
                    .collect();
                let mut payload = json!({"more": page.more});
                payload["items"] = Value::Array(items);
                serde_json::to_vec(&payload)?
            }
            "search" => {
                let mut ids = TaskStore::read_only(&self.path)?
                    .search(&q.keyword)?
                    .into_iter()
                    .collect::<BTreeSet<_>>();
                let needle = q.keyword.to_lowercase();
                for t in b.tasks.values() {
                    if [&t.title, &t.original, &t.goal, &t.background]
                        .iter()
                        .any(|s| s.to_lowercase().contains(&needle))
                    {
                        ids.insert(t.id.clone());
                    }
                }
                ids.retain(|id| b.tasks.contains_key(id) || b.archives.contains_key(id));
                serde_json::to_vec(&ids)?
            }
            "upload" => {
                let item = upload
                    .filter(|u| u.complete && u.id == *id)
                    .ok_or_else(|| Fault::invalid("未收到完整上传"))?;
                serde_json::to_vec(&self.files.put(&q.keyword, &item.data)?)?
            }
            "changes" => {
                let t = task(&b, id)?;
                if let Some(d) = b
                    .deliveries
                    .get(&t.delivery)
                    .filter(|d| !d.changes.is_empty())
                {
                    serde_json::to_vec(&json!({"changes":d.changes,"diff":d.diff}))?
                } else if !t.workspace.path.is_empty() && t.has_branch() {
                    let (changes, patch) = TaskWorkspaces(self.root.clone()).changes(t)?;
                    let diff = if patch.is_empty() {
                        None
                    } else {
                        Some(self.files.put("changes.diff", &patch)?)
                    };
                    serde_json::to_vec(&json!({"changes":changes,"diff":diff}))?
                } else {
                    serde_json::to_vec(&json!({"changes":"暂无代码改动"}))?
                }
            }
            _ => return Err(Fault::unavailable("查询已停用或不存在")),
        };
        Ok(result(seq, bytes, false))
    }
}

fn source(f: impl ToString) -> SourceError {
    SourceError(f.to_string())
}
impl EventSource for Address {
    async fn head_seq(&self) -> std::result::Result<u64, SourceError> {
        self.latest().map(|v| v.0).map_err(source)
    }
    fn scope_streams(&self, scope: &pb::SubscriptionScope) -> Vec<StreamKey> {
        if matches!(&scope.kind, Some(pb::subscription_scope::Kind::Ade(_))) {
            routes()
        } else {
            vec![]
        }
    }
    async fn replay(
        &self,
        _: &[StreamKey],
        from: u64,
        to: u64,
        limit: usize,
    ) -> std::result::Result<ReplayPage, SourceError> {
        let path = self.path.clone();
        tokio::task::spawn_blocking(move || {
            let rows = TaskStore::read_only(&path)
                .and_then(|db| db.replay(from, to, limit))
                .map_err(source)?;
            let next_from = rows.last().map_or(to, |last| last.seq);
            Ok(ReplayPage {
                events: rows.into_iter().map(routed).collect(),
                next_from,
            })
        })
        .await
        .map_err(source)?
    }
    async fn snapshot(
        &self,
        _: &[pb::SubscriptionScope],
    ) -> std::result::Result<(pb::Snapshot, u64), SourceError> {
        let (seq, b) = self.latest().map_err(source)?;
        let data = serde_json::to_vec(b.as_ref()).map_err(source)?;
        Ok((
            pb::Snapshot {
                results: vec![result(seq, data, false)],
            },
            seq,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn t13_a4_only_the_latest_history_page_includes_live_messages() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = iwork_store::DataDir::from_root(tmp.path().join("data"));
        let mut db = TaskStore::open(&dir, 1, "a").unwrap();
        let original = db.load().unwrap();
        let mut board = original.clone();
        board.tasks.insert(
            "t".into(),
            Task {
                id: "t".into(),
                ..Default::default()
            },
        );
        let record = |task: &str, id: &str| Record {
            task: task.into(),
            message: Message {
                id: id.into(),
                role: "agent".into(),
                text: format!("消息 {id}"),
                ..Default::default()
            },
        };
        let first = record("t", "first");
        let next = record("t", "next");
        let live = record("t", "open");
        let receipt = db
            .commit(Commit {
                key: "page",
                actor: "system",
                at: 2,
                answer: &Value::Null,
                previous: &original,
                current: &board,
                records: &[first.clone(), next.clone()],
            })
            .unwrap();
        db.checkpoint(&record("elsewhere", "other")).unwrap();
        db.checkpoint(&live).unwrap();
        let addr = Address {
            tx: mpsc::channel(1).0,
            view: Arc::new(RwLock::new((receipt.last, Arc::new(board)))),
            files: Files(dir.root().into()),
            path: dir.db_path(),
            root: dir.root().into(),
        };
        let page = |before| {
            let answer = addr
                .query(
                    pb::AdeQuery {
                        operation: "history".into(),
                        id: "t".into(),
                        limit: 1,
                        before,
                        ..Default::default()
                    },
                    None,
                )
                .unwrap();
            assert_eq!(answer.seq, receipt.last);
            let Some(pb::query_result::Kind::Ade(body)) = answer.kind else {
                panic!("没有任务记录")
            };
            assert!(!body.more);
            serde_json::from_slice::<Value>(&body.data).unwrap()
        };
        let rows = db.history("t", 0, 10).unwrap();
        let cursor = rows[1].0;
        assert_eq!(
            page(0),
            json!({"more":true,"items":[{"seq":cursor,"message":next.message},{"seq":0,"message":live.message}]})
        );
        assert_eq!(
            page(cursor),
            json!({"more":false,"items":[{"seq":rows[0].0,"message":first.message}]})
        );
        assert_eq!(page(rows[0].0), json!({"more":false,"items":[]}));
    }

    #[test]
    fn a2_rejects_reordered_repeated_and_interleaved_uploads() {
        let part = |id: &str, offset, last| pb::Chunk {
            upload_id: id.into(),
            offset,
            data: b"x".to_vec().into(),
            last,
        };
        let mut u = Upload::default();
        assert!(u.append(part("a", 1, false)).is_err());
        u.append(part("a", 0, false)).unwrap();
        assert!(u.append(part("b", 1, false)).is_err());
        assert!(u.append(part("a", 0, true)).is_err());
        u.append(part("a", 1, true)).unwrap();
        assert!(u.append(part("a", 2, true)).is_err());
        assert_eq!(u.data, b"xx");
    }
}

#[cfg(test)]
mod download_tests;
