use super::*;
use crate::{
    args, instance, logging,
    status::{StatusBoard, StatusIdentity},
};
use iwork_agent_acp::ade::VENDORS;
use iwork_host::autostart::{AutostartConfig, Tool, for_current_user};
use iwork_ipc::{
    LocalEndpoint, LocalListener,
    peer::SelfIdentity,
    rendezvous::{ExeStamp, ExitCode, LockInfo, Phase, Refusal},
    server::{Server, ServerConfig},
    transport::Endpoint,
};
use iwork_ports::autostart::AutostartPort;
use iwork_store::DataDir;
use std::ffi::OsString;
use std::process;

const VERSION: &str = env!("CARGO_PKG_VERSION");
pub fn run(raw: Vec<OsString>) -> process::ExitCode {
    let args = match args::parse(raw) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("iwork-daemon：{e}，拒绝启动");
            return ExitCode::Usage.code().into();
        }
    };
    let result = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .map_err(error)
        .and_then(|rt| rt.block_on(serve(args)));
    match result {
        Ok(()) => process::ExitCode::SUCCESS,
        Err(f) => {
            eprintln!("iwork-daemon：{}", f.message);
            ExitCode::Fatal.code().into()
        }
    }
}

fn home() -> Result<PathBuf> {
    std::env::home_dir().ok_or_else(|| Fault::internal("找不到用户目录"))
}
fn work_root() -> Result<PathBuf> {
    if let Some(p) = std::env::var_os("IWORK_WORK_ROOT").filter(|p| !p.is_empty()) {
        return Ok(PathBuf::from(p));
    }
    Ok(home()?.join("iWork"))
}
fn adapters(dir: &Path) -> Adapters {
    #[cfg(target_os = "macos")]
    let root = dir.join("../Resources/ade");
    #[cfg(not(target_os = "macos"))]
    let root = dir.join("ade");
    #[cfg(debug_assertions)]
    if !root.is_dir() {
        return Adapters::development();
    }
    Adapters::new(root)
}
pub(super) async fn autostart(enabled: bool) -> Result<()> {
    let cfg = AutostartConfig {
        program: std::env::current_exe().map_err(error)?,
        home: home()?,
        tool: Tool::System,
        assume_supported: false,
    };
    for_current_user(cfg).set(enabled).await.map_err(error)
}

async fn serve(args: args::DaemonArgs) -> Result<()> {
    let (own, audit) = SelfIdentity::detect_deferred().map_err(error)?;
    let data = DataDir::locate().map_err(error)?;
    data.ensure_layout().map_err(error)?;
    let ep = LocalEndpoint::for_current_user().map_err(error)?;
    let run = ep
        .run_dir()
        .ok_or_else(|| Fault::unavailable("缺少本机通信目录"))?;
    let Endpoint::Unix(path) = ep.endpoint() else {
        return Err(Fault::unavailable("此系统不支持本机通信"));
    };
    let info = LockInfo {
        pid: process::id(),
        version: VERSION.into(),
        started_at_ms: now(),
    };
    let _guard = match instance::acquire(&data.run(), run, &info).map_err(error)? {
        instance::LockOutcome::Acquired(lock) => lock,
        instance::LockOutcome::HeldByOther(_) if args.service => {
            instance::wait_for_all(&data.run(), run, Duration::from_millis(300)).map_err(error)?
        }
        instance::LockOutcome::HeldByOther(_) => return Ok(()),
    };
    let _logging = logging::init(&data.logs());
    audit.record();
    let mut config = ServerConfig::new(VERSION);
    config.trust = args.trust;
    let status = StatusBoard::create(
        run,
        StatusIdentity {
            version: VERSION.into(),
            protocol_major: config.protocol_major,
            exe_stamp: ExeStamp::of(&std::env::current_exe().map_err(error)?).map_err(error)?,
            log_dir: data.logs(),
        },
        Phase::Starting {
            step: "store".into(),
        },
    );
    let db = TaskStore::open(&data, now(), VENDORS[0].id).inspect_err(|f| {
        status.set_phase(Phase::Refused(Refusal::StoreOpenFailed {
            message: f.message.clone(),
        }));
    })?;
    let head = db.head()?;
    let board = Arc::new(db.load()?);
    let root = work_root()?;
    std::fs::create_dir_all(root.join("orchestrator")).map_err(error)?;
    let spaces = TaskWorkspaces(root.clone());
    let adapters = adapters(&own.exe_dir);
    let (tx, rx) = mpsc::channel(1024);
    let addr = Address {
        tx,
        view: Arc::new(RwLock::new((head, board.clone()))),
        files: Files(data.root().to_owned()),
        path: data.db_path(),
        root,
    };
    let (server, publisher) =
        Server::new(config, own, ipc::Handler::new(addr.clone()), addr.clone());
    let writer = Writer {
        db,
        board,
        addr,
        publisher,
        spaces,
        adapters,
        runs: BTreeMap::new(),
        forms: BTreeMap::new(),
        streams: BTreeMap::new(),
        processing: BTreeSet::new(),
        detecting: false,
        detected: false,
        head,
    };
    let listener = LocalListener::bind(path).map_err(error)?;
    let shutdown = CancellationToken::new();
    let mut term =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).map_err(error)?;
    let stop = shutdown.clone();
    let mut db_thread = tokio::task::spawn_blocking(move || {
        tokio::runtime::Handle::current().block_on(writer.run(rx, stop))
    });
    let mut serving = tokio::spawn(server.serve(listener, shutdown.clone()));
    tracing::info!(head, "iWork ready");
    status.set_phase(Phase::Ready);
    let outcome = tokio::select! {
        _=term.recv()=>Ok(()),
        ctrl=tokio::signal::ctrl_c()=>ctrl.map_err(error),
        r=&mut serving=>r.map_err(error).and_then(|_|Err(Fault::internal("本机通信异常退出"))),
        r=&mut db_thread=>r.map_err(error).and_then(|r|r)
    };
    shutdown.cancel();
    if !serving.is_finished() {
        serving.await.map_err(error)?;
    }
    if !db_thread.is_finished() {
        db_thread.await.map_err(error)??;
    }
    status.set_phase(Phase::Exited {
        code: if outcome.is_ok() {
            ExitCode::Stopped
        } else {
            ExitCode::Fatal
        },
        reason: None,
        message: outcome.as_ref().err().map(|f| f.message.clone()),
    });
    logging::flush_global();
    outcome
}
