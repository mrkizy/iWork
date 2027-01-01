//! 先恢复到一致视图，再允许本机客户端建连。磁盘完成整包替换后才重启。
use super::*;
use crate::{
    args::DaemonArgs,
    boot::{self, *},
    dev,
    exit::{exited, process_status, stop_code},
    install_watch,
    instance::{self, LockOutcome, StandbyAction},
    logging::{self, AuditSignal, LogGuard},
    status::{StatusBoard, StatusIdentity},
    stop::StopSwitch,
};
use iwork_agent_acp::ade::VENDORS;
use iwork_host::autostart::{AutostartConfig, Tool, for_current_user};
use iwork_ipc::{
    LocalEndpoint, LocalListener,
    peer::StartupAudit,
    rendezvous::{ExeStamp, ExitCode, LockInfo, Phase, Refusal, StopReason},
    server::{Server, ServerConfig},
};
use iwork_ports::autostart::AutostartPort;
use iwork_store::DataDir;
use std::ffi::OsString;
use tokio::sync::broadcast;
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

pub struct Places {
    /// socket 目录（会合点）。
    pub socket_run: PathBuf,
    pub socket_path: PathBuf,
    pub data: DataDir,
}

fn locate() -> std::result::Result<Places, BootError> {
    let fail = |m: String| BootError::Endpoint(m);
    // 测试用：第 1 步已定下身份、日志还没装时停住（证明日志装好后补记的清单审计是第 1 步的快照，没有重读）
    dev::pause_at(Step::Endpoint.name());
    if dev::fail_at(Step::Endpoint.name()) {
        return Err(fail("开发注入：端点不可用".into()));
    }
    let endpoint = LocalEndpoint::for_current_user().map_err(|e| fail(e.to_string()))?;
    let socket_run = endpoint
        .run_dir()
        .ok_or_else(|| fail("端点没有 socket 目录".into()))?
        .to_path_buf();
    let socket_path = match endpoint.endpoint() {
        iwork_ipc::transport::Endpoint::Unix(p) => p.clone(),
        other => return Err(fail(format!("端点不是 Unix socket：{other:?}"))),
    };
    let data = DataDir::locate().map_err(|e| fail(e.to_string()))?;
    data.ensure_layout().map_err(|e| fail(e.to_string()))?;
    Ok(Places {
        socket_run,
        socket_path,
        data,
    })
}

pub fn run_identified(
    args: DaemonArgs,
    raw: Vec<OsString>,
    id: Identity,
    audit: StartupAudit,
) -> std::process::ExitCode {
    let managed = args.service;
    let places = match locate() {
        Ok(p) => p,
        Err(e) => {
            report(&e);
            return status_of(process_status(&e.exit_phase(), managed));
        }
    };
    // 第 3 步：锁
    let info = LockInfo {
        pid: std::process::id(),
        version: VERSION.into(),
        started_at_ms: now(),
    };
    let lock = match instance::acquire(&places.data.run(), &places.socket_run, &info) {
        Ok(LockOutcome::Acquired(l)) => l,
        Ok(LockOutcome::HeldByOther(holder)) => {
            if managed {
                return standby(&places, &id.exe, &raw);
            }
            eprintln!(
                "iwork-daemon：已有后台服务在运行（pid {}），本实例让路",
                holder.map_or_else(|| "未知".into(), |h| h.pid.to_string())
            );
            return status_of(process_status(&exited(ExitCode::Stopped), managed));
        }
        Err(e) => {
            let e = BootError::Endpoint(format!("加锁失败：{e}"));
            report(&e);
            return status_of(process_status(&e.exit_phase(), managed));
        }
    };
    // 第 4 步：状态文件与日志。拿到锁才算状态文件的主人
    let board = StatusBoard::create(
        &places.socket_run,
        StatusIdentity {
            version: VERSION.into(),
            protocol_major: iwork_proto::PROTOCOL_MAJOR,
            exe_stamp: id.exe_stamp,
            log_dir: places.data.logs(),
        },
        starting(Step::StatusLog),
    );
    let log = logging::init(&places.data.logs());
    // 第 1 步读清单时还没有日志，那一刻的快照到这里才记（T03 方案 2.12）。没拿到锁的实例不记：日志归持锁者
    audit.record();
    let exe = id.exe.clone();
    let phase = run_locked(args, raw.clone(), id, places, board.clone(), &log);
    tracing::info!(code = process_status(&phase, managed), "后台服务退出");
    // 测试用：状态已写定、锁还在手里时停住，好让等锁的实例在「前任刚退出」的那一刻接手
    dev::pause_at(PAUSE_BEFORE_EXIT);
    drop(log);
    drop(lock);
    // 停机表第 8 步「升级」一列：原地换成磁盘上的程序（锁、socket 随 CLOEXEC 关掉），新程序从启动表第 1 步来
    if let Phase::Exited {
        reason: Some(StopReason::Upgrade),
        ..
    } = phase
    {
        dev::pause_at(boot::PAUSE_BEFORE_UPGRADE_EXEC);
        let err = exec_self(&exe, &raw);
        eprintln!("iwork-daemon：自行重启时 exec 失败：{err}");
    }
    status_of(process_status(&phase, managed))
}

/// 托管实例撞锁：阻塞等锁，前任没了照角色表决定接不接班（方案 2.3）。
fn standby(places: &Places, exe: &Path, raw: &[OsString]) -> std::process::ExitCode {
    eprintln!("iwork-daemon：已有后台服务在运行，托管实例等锁接班");
    let lock = match instance::wait_for_all(
        &places.data.run(),
        &places.socket_run,
        std::time::Duration::from_millis(200),
    ) {
        Ok(l) => l,
        Err(e) => {
            let e = BootError::Endpoint(format!("等锁失败：{e}"));
            report(&e);
            return status_of(process_status(&e.exit_phase(), true));
        }
    };
    let prev = iwork_ipc::rendezvous::read_status(&places.socket_run);
    let disk = ExeStamp::of(exe).ok();
    match instance::standby_action(prev.as_ref(), disk) {
        StandbyAction::StandDown => {
            eprintln!(
                "iwork-daemon：前任的停机原因不要求再起（{:?}），不接班",
                prev.map(|p| p.phase)
            );
            status_of(process_status(&exited(ExitCode::Stopped), true))
        }
        StandbyAction::TakeOver => {
            drop(lock);
            let err = exec_self(exe, raw);
            eprintln!("iwork-daemon：接班时 exec 失败：{err}");
            status_of(process_status(&exited(ExitCode::RestartRequested), true))
        }
    }
}

/// 原地换成磁盘上的程序（同样的参数）。成功不返回。
pub fn exec_self(exe: &Path, raw: &[OsString]) -> std::io::Error {
    use std::os::unix::process::CommandExt;
    std::process::Command::new(exe).args(raw).exec()
}

/// 第 5 步起的全部。`board` 已经写过 `Starting{status+log}`。
fn run_locked(
    args: DaemonArgs,
    _raw: Vec<OsString>,
    id: Identity,
    places: Places,
    board: StatusBoard,
    log: &LogGuard,
) -> Phase {
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("iwork-daemon")
        .worker_threads(4)
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            return fail(
                &board,
                BootError::Fatal {
                    step: Step::StatusLog,
                    message: format!("起异步运行时失败：{e}"),
                },
            );
        }
    };
    let phase = runtime.block_on(boot_and_serve(
        args,
        id,
        places,
        board.clone(),
        log.audit.clone(),
    ));
    // 停机第 7 步的硬上限归停机流程；这里只给运行时里残留的任务一点时间
    runtime.shutdown_timeout(Duration::from_secs(1));
    phase
}

fn fail(board: &StatusBoard, e: BootError) -> Phase {
    tracing::error!(code = e.code().code(), "启动失败");
    eprintln!(
        "iwork-daemon：启动失败（逻辑退出码 {}）：{e:?}",
        e.code().code()
    );
    if let Some(p) = e.status() {
        board.set_phase(p);
    }
    e.exit_phase()
}

/// 进入某一步：状态文件写 `Starting{step}`；开发构建可在这里停住或注入失败。
fn enter(board: &StatusBoard, step: Step) -> bool {
    board.set_phase(starting(step));
    dev::pause_at(step.name());
    !dev::fail_at(step.name())
}

#[cfg(not(feature = "dev"))]
fn install_timing() -> install_watch::Timing {
    install_watch::Timing::REAL
}

/// 开发构建：`IWORK_DEV_INSTALL_FAST=<n>` 把安装检查的全部时长除以 n（真进程测试用；单测用暂停的时钟量真值）。
#[cfg(feature = "dev")]
fn install_timing() -> install_watch::Timing {
    match std::env::var("IWORK_DEV_INSTALL_FAST")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        Some(div) => install_watch::Timing::scaled(div),
        None => install_watch::Timing::REAL,
    }
}

async fn boot_and_serve(
    args: DaemonArgs,
    id: Identity,
    places: Places,
    status: StatusBoard,
    audit: broadcast::Sender<AuditSignal>,
) -> Phase {
    let phase = match serve(args, id, places, &status, audit).await {
        Ok(reason) => Phase::Exited {
            code: stop_code(reason),
            reason: Some(reason),
            message: None,
        },
        Err(e) => return fail(&status, e),
    };
    status.set_phase(phase.clone());
    logging::flush_global();
    phase
}
fn at(step: Step) -> impl FnOnce(Fault) -> BootError {
    move |error| BootError::Fatal {
        step,
        message: error.message,
    }
}
fn stage(status: &StatusBoard, step: Step) -> std::result::Result<(), BootError> {
    if enter(status, step) {
        Ok(())
    } else {
        Err(injected(step))
    }
}
fn refused(f: Fault) -> BootError {
    BootError::Refused(Refusal::StoreOpenFailed { message: f.message })
}
async fn serve(
    args: DaemonArgs,
    id: Identity,
    places: Places,
    status: &StatusBoard,
    audit: broadcast::Sender<AuditSignal>,
) -> std::result::Result<StopReason, BootError> {
    let data = places.data;
    if !enter(status, Step::Store) {
        return Err(refused(Fault::internal("开发注入的失败")));
    }
    if let Some(other) = iwork_store::ade::preflight(&data, now()).map_err(refused)? {
        return Err(BootError::Refused(Refusal::ProtocolMajorMismatch {
            database: other.database,
            program: iwork_proto::PROTOCOL_MAJOR,
            backup: other.backup,
        }));
    }
    let db = TaskStore::open(&data, now(), VENDORS[0].id).map_err(refused)?;
    stage(status, Step::Compat)?;
    let head = db.head().map_err(at(Step::Compat))?;
    let board = Arc::new(db.load().map_err(at(Step::Compat))?);
    stage(status, Step::Artifacts)?;
    let root = work_root().map_err(at(Step::Artifacts))?;
    std::fs::create_dir_all(root.join("orchestrator"))
        .map_err(error)
        .map_err(at(Step::Artifacts))?;
    let spaces = TaskWorkspaces(root.clone());
    let own = id.own.clone();
    let adapters = adapters(&own.exe_dir);
    let mut config = ServerConfig::new(VERSION);
    config.trust = args.trust;
    stage(status, Step::Server)?;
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
    let mut writer = Writer {
        db,
        board,
        addr,
        publisher,
        spaces,
        adapters,
        runs: BTreeMap::new(),
        forms: BTreeMap::new(),
        streams: BTreeMap::new(),
        home_message: None,
        processing: BTreeSet::new(),
        detection: Default::default(),
        detected: false,
        head,
    };

    stage(status, Step::Recovery)?;
    writer.recover().map_err(at(Step::Recovery))?;
    if !enter(status, Step::Bind) {
        return Err(BootError::Bind("开发注入的失败".into()));
    }
    let listener =
        LocalListener::bind(&places.socket_path).map_err(|e| BootError::Bind(e.to_string()))?;
    stage(status, Step::Tasks)?;
    let shutdown = CancellationToken::new();
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .map_err(error)
        .map_err(at(Step::Tasks))?;
    let stop = shutdown.clone();
    let switch = StopSwitch::new();
    let monitor = install_watch::run(
        Arc::new(install_watch::RealDisk {
            daemon_path: id.exe,
            running: id.running_image.clone(),
            own: id.own,
            forms: crate::install::forms(),
        }),
        install_timing(),
        tokio::time::Instant::from_std(id.started),
        switch.clone(),
        audit.subscribe(),
        Arc::default(),
    );
    let mut db_thread = tokio::task::spawn_blocking(move || {
        tokio::runtime::Handle::current().block_on(writer.run(rx, stop))
    });
    let mut serving = tokio::spawn(server.serve(listener, shutdown.clone()));
    status.set_phase(Phase::Ready);
    tracing::info!(version=VERSION,head,image=%id.running_image,since_start_ms=id.started.elapsed().as_millis() as u64,"后台服务就绪");
    let outcome = tokio::select! {
        _=term.recv()=>Ok(StopReason::Signal),
        ctrl=tokio::signal::ctrl_c()=>ctrl.map(|_|StopReason::Signal).map_err(error),
        _=monitor=>Err(Fault::internal("安装检查异常退出")),
        reason=switch.wait()=>Ok(reason),
        r=&mut serving=>r.map_err(error).and_then(|_|Err(Fault::internal("本机通信异常退出"))),
        r=&mut db_thread=>r.map_err(error).and_then(|r|r).and_then(|_|Err(Fault::internal("写入服务异常退出"))),
    };
    status.set_phase(Phase::Stopping {
        reason: outcome.as_ref().copied().unwrap_or(StopReason::Fatal),
    });
    shutdown.cancel();
    let drain = async {
        if !serving.is_finished() {
            serving.await.map_err(error)?;
        }
        if !db_thread.is_finished() {
            db_thread.await.map_err(error)??;
        }
        outcome
    };
    tokio::time::timeout(Duration::from_secs(15), drain)
        .await
        .map_err(|_| BootError::Fatal {
            step: Step::Tasks,
            message: "停止工作超时".into(),
        })?
        .map_err(at(Step::Tasks))
}
