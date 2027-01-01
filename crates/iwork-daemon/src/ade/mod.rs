//! 后台拥有唯一的可写投影。ACP、项目准备、检查和 IPC 都用消息返回这里提交。
mod boot;
mod catalog;
mod checks;
mod ipc;
mod runtime;
mod signals;
mod standby;
mod writer;
pub(crate) use boot::run_identified;

use iwork_agent_acp::ade::Adapters;
use iwork_app::ade::{Application, project, tools};
use iwork_core::ade::*;
use iwork_domain::ade::*;
use iwork_ipc::server::{Published, Publisher, RoutedEvent};
use iwork_ports::ade::*;
use iwork_proto::{pb, routing::StreamKey};
use iwork_store::ade::{Files, TaskStore};
use iwork_vcs_git::TaskWorkspaces;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

fn now() -> Time {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
fn id() -> Id {
    ulid::Ulid::generate().to_string()
}
fn offline() -> Fault {
    Fault::unavailable("后台已停止，请重新连接")
}
fn error(e: impl ToString) -> Fault {
    Fault::internal(e.to_string())
}
fn routes() -> Vec<StreamKey> {
    vec![StreamKey::all("ade")]
}
fn routed(event: pb::PersistedEvent) -> Arc<RoutedEvent> {
    Arc::new(RoutedEvent::new(event, routes()))
}

type Reply<T> = oneshot::Sender<Result<T>>;

enum Event {
    Command {
        key: Id,
        op: String,
        args: Value,
        files: Vec<FileRef>,
        reply: Reply<Receipt>,
    },
    Register {
        key: Id,
        project: Result<Project>,
        reply: Reply<Receipt>,
    },
    Signal {
        task: Id,
        worker: Id,
        signal: Signal,
        reply: Reply<Value>,
    },
    Idle {
        task: Id,
        worker: Id,
        next: oneshot::Sender<SessionRequest>,
    },
    Finished {
        task: Id,
        worker: Id,
        result: Result<()>,
    },
    Checked {
        task: Id,
        landing: bool,
        result: Result<checks::Report>,
    },
    Providers(Vec<Provider>),
    Catalog(Provider),
    DetectionDone,
    ExternalError(String),
}

#[derive(Clone)]
struct Address {
    tx: mpsc::Sender<Event>,
    view: Arc<RwLock<(u64, Arc<Board>)>>,
    files: Files,
    path: PathBuf,
    root: PathBuf,
}
impl Address {
    fn latest(&self) -> Result<(u64, Arc<Board>)> {
        self.view
            .read()
            .map(|v| v.clone())
            .map_err(|_| Fault::internal("读取后台视图失败"))
    }
    async fn post(&self, event: Event) -> Result<()> {
        self.tx.send(event).await.map_err(|_| offline())
    }
}
struct Running {
    // 同一进程可服务多个回合。回合编号以任务投影上的 attempt 为准。
    worker: Id,
    vendor: Id,
    cancel: CancellationToken,
    idle: Option<standby::Idle>,
}
struct Output {
    source: Id,
    message: Id,
    home_paragraph: bool,
    record: Record,
    checkpointed: Instant,
    dirty: bool,
}

struct Writer {
    db: TaskStore,
    board: Arc<Board>,
    addr: Address,
    publisher: Publisher,
    spaces: TaskWorkspaces,
    adapters: Adapters,
    runs: BTreeMap<Id, Running>,
    forms: BTreeMap<Id, Reply<Value>>,
    streams: BTreeMap<Id, Vec<Output>>,
    home_message: Option<Id>,
    processing: BTreeSet<Id>,
    detection: catalog::Detection,
    detected: bool,
    head: u64,
}

fn transient(publisher: &Publisher, d: pb::AdeDelta) {
    publisher.publish(Published::Transient {
        event: pb::TransientEvent {
            event: Some(pb::transient_event::Event::AdeDelta(d)),
        },
        routes: routes(),
    });
}
