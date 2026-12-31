//! 启动身份与状态。拒绝、临时故障、升级三类退出分别通知托管器。
use crate::dev;
use crate::exit::{exited, process_status};
use iwork_ipc::peer::{self, ImageId, SelfIdentity, StartupAudit};
use iwork_ipc::rendezvous::{ExeStamp, ExitCode, Phase, Refusal};
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Instant;
/// 开发构建的暂停点：状态已写定、锁还没放（见 [`dev`]）。
pub const PAUSE_BEFORE_EXIT: &str = "before-exit";

/// 开发构建的暂停点：升级停机走完、锁已放开，原地 `exec` 之前（S7g：别的进程在这个瞬间接手）。
pub const PAUSE_BEFORE_UPGRADE_EXEC: &str = "upgrade-exec";

/// 在 Windows 上启动即拒绝时的说明（方案 2.15）。
pub const WINDOWS_UNSUPPORTED: &str =
    "ADE 不支持 Windows：对端映像校验未通过实测（t0-findings 6.4）";

/// 本程序的版本（写进锁文件与状态文件）。
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 启动表的步骤，按执行顺序。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Identity,
    Endpoint,
    StatusLog,
    Store,
    Compat,
    Artifacts,
    Recovery,
    Server,
    Bind,
    Tasks,
}

impl Step {
    /// 写进状态文件的步骤名；也是开发构建故障注入点的点名。
    pub fn name(self) -> &'static str {
        match self {
            Step::Identity => "identity",
            Step::Endpoint => "endpoint",
            Step::StatusLog => "status+log",
            Step::Store => "store",
            Step::Compat => "compat",
            Step::Artifacts => "artifacts",
            Step::Recovery => "recovery",
            Step::Server => "server",
            Step::Bind => "bind",
            Step::Tasks => "tasks",
        }
    }
}

/// 启动失败。变体就是 2.2 启动失败表里的格子。
#[derive(Debug, Clone, PartialEq)]
pub enum BootError {
    /// 第 1 步：算不出自己的身份（含运行映像身份）。不写状态。`kind` 是把磁盘再看一遍之后的分类
    /// （方案 2.2「第 1 步失败分两种」）：决定逻辑码是 14 还是 10。
    Identity {
        kind: crate::install::IdentityFailure,
        message: String,
    },
    /// 第 2 步：端点或数据目录不可用。不写状态。
    Endpoint(String),
    /// 第 5 步存储拒绝打开；第 5a、9 步读到不认识的事件种类。写 `Refused`。
    Refused(Refusal),
    /// 第 10 步：拿到锁却绑不上 socket。写 `Exited{13}`（可重试，不是 `Refused`）。
    Bind(String),
    /// 第 5a、6、8、9、11 步的其他失败。写 `Exited{20}`。
    Fatal { step: Step, message: String },
}

impl BootError {
    pub fn code(&self) -> ExitCode {
        match self {
            BootError::Identity { kind, .. } => kind.code(),
            BootError::Endpoint(_) => ExitCode::EndpointRefused,
            BootError::Refused(_) => ExitCode::StoreRefused,
            BootError::Bind(_) => ExitCode::BindFailed,
            BootError::Fatal { .. } => ExitCode::Fatal,
        }
    }

    /// 要写进状态文件的阶段；还没拿锁就失败的（不是状态文件的主人）为 `None`。
    pub fn status(&self) -> Option<Phase> {
        match self {
            BootError::Identity { .. } | BootError::Endpoint(_) => None,
            BootError::Refused(r) => Some(Phase::Refused(r.clone())),
            BootError::Bind(message) => Some(Phase::Exited {
                code: ExitCode::BindFailed,
                reason: None,
                message: Some(message.clone()),
            }),
            BootError::Fatal { step, message } => Some(Phase::Exited {
                code: ExitCode::Fatal,
                reason: None,
                message: Some(format!("{}：{message}", step.name())),
            }),
        }
    }

    /// 算进程退出状态用的阶段：写了状态的就是那一份，没写的对本地构造的 `Exited` 算（同一个函数）。
    pub fn exit_phase(&self) -> Phase {
        self.status().unwrap_or_else(|| exited(self.code()))
    }

    fn message(&self) -> String {
        match self {
            BootError::Identity { kind, message } => format!("{message}；{}", kind.describe()),
            BootError::Endpoint(m) | BootError::Bind(m) => m.clone(),
            BootError::Refused(r) => format!("{r:?}"),
            BootError::Fatal { step, message } => format!("{}：{message}", step.name()),
        }
    }
}
/// 第 1 步的结果：进程的身份与启动快照。
pub struct Identity {
    pub own: SelfIdentity,
    /// 运行映像的身份，启动时取一次，之后只读（方案 2.9）。
    pub running_image: ImageId,
    /// 本进程的可执行文件路径与它在启动那一刻的戳。
    pub exe: PathBuf,
    pub exe_stamp: ExeStamp,
    /// 第 1 步开始时的单调读数：自行重启的冷却从它算起。
    pub started: Instant,
}

/// 身份之外还交回启动时的清单审计：第 1 步时文件日志还没装，由拿到锁、装好日志的一方记（[`StartupAudit`]）。
fn identify(started: Instant) -> Result<(Identity, StartupAudit), BootError> {
    // 取戳是第 1 步的第一件事：失败之后再取一次来比，看程序文件在这期间动没动（方案 2.2）
    let exe = std::env::current_exe().map_err(|e| format!("取不到本进程的可执行文件路径：{e}"));
    let stamp_before = exe.as_ref().ok().and_then(|p| ExeStamp::of(p).ok());
    dev::pause_at(Step::Identity.name());
    // 两样身份各取各的：一样失败不妨碍取另一样（分类时要用运行身份）
    let own = if dev::fail_at(Step::Identity.name()) {
        Err("开发注入：取身份失败".to_owned())
    } else {
        SelfIdentity::detect_deferred().map_err(|e| e.to_string())
    };
    let running = peer::running_image_id().map_err(|e| format!("取运行映像身份失败：{e}"));
    let stamp = match &exe {
        Ok(p) => ExeStamp::of(p).map_err(|e| format!("读 {} 的元数据失败：{e}", p.display())),
        Err(e) => Err(e.clone()),
    };
    match (own, running, exe, stamp, stamp_before) {
        // 全都取到就成功；开头的戳只在失败后的分类里用，不另加成功的条件
        (Ok((own, audit)), Ok(running_image), Ok(exe), Ok(exe_stamp), _) => Ok((
            Identity {
                own,
                running_image,
                exe,
                exe_stamp,
                started,
            },
            audit,
        )),
        (own, running, exe, stamp, stamp_before) => {
            let message = [own.err(), running.as_ref().err().cloned(), stamp.err()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join("；");
            let kind = classify_on_disk(running.ok().as_ref(), exe.ok().as_deref(), stamp_before);
            let message = if cfg!(windows) {
                format!("{WINDOWS_UNSUPPORTED}（{message}）")
            } else {
                message
            };
            Err(BootError::Identity { kind, message })
        }
    }
}

/// 第 1 步失败后把磁盘再看一遍，全用现成的判断（方案 2.2）：后台是不是我（2.9 第一问的那一半）、戳、装齐（2.9 第二问）。
fn classify_on_disk(
    running: Option<&ImageId>,
    exe: Option<&std::path::Path>,
    stamp_before: Option<ExeStamp>,
) -> crate::install::IdentityFailure {
    let daemon_is_me = match (running, exe) {
        (Some(r), Some(p)) => Some(
            crate::install::read_disk(p, r)
                .daemon
                .is_some_and(|ids| ids.contains(r)),
        ),
        _ => None,
    };
    let stamp_after = exe.and_then(|p| ExeStamp::of(p).ok());
    let complete = exe.and_then(std::path::Path::parent).is_some_and(|dir| {
        crate::install::installed_complete(&crate::install::forms(), dir).complete
    });
    crate::install::classify_identity_failure(
        !cfg!(windows),
        daemon_is_me,
        stamp_before,
        stamp_after,
        complete,
    )
}

pub(crate) fn report(err: &BootError) {
    eprintln!(
        "iwork-daemon：启动失败（逻辑退出码 {}）：{}",
        err.code().code(),
        err.message()
    );
}

pub(crate) fn status_of(code: u8) -> std::process::ExitCode {
    std::process::ExitCode::from(code)
}

/// 进程入口：解析参数 → 启动表 → 运行 → 退出状态。
pub fn run(raw: Vec<OsString>) -> std::process::ExitCode {
    let managed = crate::args::is_service(&raw);
    let args = match crate::args::parse(raw.clone()) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("iwork-daemon：{e}，拒绝启动");
            return status_of(process_status(&exited(ExitCode::Usage), managed));
        }
    };
    #[cfg(feature = "dev")]
    if args.trust == iwork_ipc::peer::TrustPolicy::DevTrust {
        eprintln!("iwork-daemon：--dev-trust 已开启，跳过签名校验（同用户照查），只用于开发");
    }
    let started = Instant::now();
    let (identity, audit) = match identify(started) {
        Ok(i) => i,
        Err(e) => {
            report(&e);
            return status_of(process_status(&e.exit_phase(), managed));
        }
    };
    crate::ade::run_identified(args, raw, identity, audit)
}
pub fn injected(step: Step) -> BootError {
    BootError::Fatal {
        step,
        message: "开发注入的失败".into(),
    }
}

pub fn starting(step: Step) -> Phase {
    Phase::Starting {
        step: step.name().into(),
    }
}
