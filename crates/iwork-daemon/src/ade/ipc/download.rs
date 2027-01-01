//! 一次连续的分片读取只使用同一份完整验过摘要的内容。
//! 整个后台最多留一个未结束的快照。错页或另一连接的请求会按普通文件读取处理。
use super::*;

const RETENTION: Duration = Duration::from_secs(10);

struct Snapshot {
    connection: u64,
    file: FileRef,
    data: Vec<u8>,
    deadline: tokio::time::Instant,
}

struct Pending {
    snapshot: Arc<Snapshot>,
    next: u64,
}

#[derive(Default)]
pub(super) struct Downloads {
    pending: Arc<Mutex<Option<Pending>>>,
}

impl Downloads {
    pub fn close(&self, connection: u64) {
        if let Ok(mut slot) = self.pending.lock() {
            slot.take_if(|p| p.snapshot.connection == connection);
        }
    }

    pub async fn read(
        &self,
        addr: &Address,
        connection: u64,
        q: pb::AdeQuery,
    ) -> Result<pb::QueryResult> {
        let file: FileRef = serde_json::from_str(&q.keyword)?;
        let (seq, _) = addr.latest()?;
        let previous = self
            .pending
            .lock()
            .map_err(|_| offline())?
            .take()
            .filter(|p| {
                p.next == q.before
                    && p.snapshot.file == file
                    && p.snapshot.connection == connection
                    && p.snapshot.deadline > tokio::time::Instant::now()
            });
        let resume = previous.is_some();
        let snapshot = match previous {
            Some(p) => p.snapshot,
            None => {
                let files = addr.files.clone();
                let (file, data) =
                    tokio::task::spawn_blocking(move || files.read(&file).map(|data| (file, data)))
                        .await
                        .map_err(error)??;
                Arc::new(Snapshot {
                    connection,
                    file,
                    data,
                    deadline: tokio::time::Instant::now() + RETENTION,
                })
            }
        };
        let result = frame(seq, &snapshot.data, q.before)?;
        let next = q.before + PAGE_BYTES as u64;
        if next < snapshot.file.size && snapshot.deadline > tokio::time::Instant::now() {
            if !resume {
                self.expire(&snapshot);
            }
            *self.pending.lock().map_err(|_| offline())? = Some(Pending { snapshot, next });
        }
        Ok(result)
    }

    // 计时器只保留弱引用。上一笔到期时不可清掉下一笔。
    fn expire(&self, snapshot: &Arc<Snapshot>) {
        let pending = Arc::downgrade(&self.pending);
        let until = snapshot.deadline;
        let key = Arc::downgrade(snapshot);
        tokio::spawn(async move {
            tokio::time::sleep_until(until).await;
            if let Some(cache) = pending.upgrade()
                && let Ok(mut slot) = cache.lock()
            {
                slot.take_if(|p| key.ptr_eq(&Arc::downgrade(&p.snapshot)));
            }
        });
    }
}

#[cfg(test)]
impl Downloads {
    pub fn occupied(&self) -> bool {
        self.pending.lock().unwrap().is_some()
    }
}
