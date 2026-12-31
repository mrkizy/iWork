//! 桌面客户端的拨号器 `AppDialer`（T04p 方案 4.7）：取身份、建拨号器放在 `dial()` 里，建不成回 `Environment`、
//! 修好后点「重试」能连上，建成之后不再重建。连假后台，只在 Unix 上编译。
#![cfg(unix)]

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use iwork_client_core::{AppDialer, DialError, Dialer, DialerParts, DirectDialer};
use iwork_ipc::LocalEndpoint;
use iwork_ipc::peer::SelfIdentity;
use support::{FakeDaemon, self_trusting_identity};
use tokio::time::timeout;
const WAIT: Duration = Duration::from_secs(20);

/// 可计数、可控的两样：身份取不取得到、端点目录安不安全由测试拨；建出来的是连假后台的 `DirectDialer`。
/// 端点按 `LocalEndpoint::in_run_dir` 取：目录权限不对时它报错（和真实客户端建拨号器时同一个检查）。
struct Parts {
    run_dir: std::path::PathBuf,
    identity_fails: Arc<AtomicBool>,
    identities: Arc<AtomicUsize>,
    builds: Arc<AtomicUsize>,
}

impl DialerParts for Parts {
    type Inner = DirectDialer;

    fn identity(&mut self) -> Result<SelfIdentity, String> {
        self.identities.fetch_add(1, Ordering::SeqCst);
        if self.identity_fails.load(Ordering::SeqCst) {
            return Err("测试：取身份失败".into());
        }
        self_trusting_identity().map_err(|e| e.to_string())
    }

    fn build(&mut self, own: &SelfIdentity) -> Result<DirectDialer, String> {
        self.builds.fetch_add(1, Ordering::SeqCst);
        let ep = LocalEndpoint::in_run_dir(&self.run_dir).map_err(|e| e.to_string())?;
        Ok(DirectDialer::new(
            ep.endpoint().clone(),
            own.clone(),
            "test",
        ))
    }
}

struct World {
    _dir: tempfile::TempDir,
    run_dir: std::path::PathBuf,
    _daemon: FakeDaemon,
    identity_fails: Arc<AtomicBool>,
    identities: Arc<AtomicUsize>,
    builds: Arc<AtomicUsize>,
}

impl World {
    async fn new() -> World {
        let dir = tempfile::Builder::new()
            .prefix("t04p")
            .tempdir_in("/tmp")
            .unwrap();
        let run_dir = dir.path().join("run");
        std::fs::create_dir(&run_dir).unwrap();
        set_mode(&run_dir, 0o700);
        let ep = LocalEndpoint::in_run_dir(&run_dir).unwrap();
        let socket = match ep.endpoint() {
            iwork_ipc::transport::Endpoint::Unix(p) => p.clone(),
            other => panic!("{other:?}"),
        };
        let daemon = FakeDaemon::start(socket).await.unwrap();
        World {
            _dir: dir,
            run_dir,
            _daemon: daemon,
            identity_fails: Arc::default(),
            identities: Arc::default(),
            builds: Arc::default(),
        }
    }

    fn dialer(&self) -> AppDialer<Parts> {
        AppDialer::new(Parts {
            run_dir: self.run_dir.clone(),
            identity_fails: self.identity_fails.clone(),
            identities: self.identities.clone(),
            builds: self.builds.clone(),
        })
    }
}

fn set_mode(dir: &std::path::Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn environment_error_then_fix_then_retry_connects() {
    let w = World::new().await;
    let mut dial = w.dialer();
    set_mode(&w.run_dir, 0o777);
    assert!(matches!(dial.dial().await, Err(DialError::Environment(_))));
    assert_eq!(w.builds.load(Ordering::SeqCst), 1);
    set_mode(&w.run_dir, 0o700);
    timeout(WAIT, dial.dial()).await.unwrap().unwrap();
    assert_eq!(w.builds.load(Ordering::SeqCst), 2);
}
#[tokio::test(flavor = "multi_thread")]
async fn identity_and_launcher_are_built_once() {
    let w = World::new().await;
    let mut dial = w.dialer();
    timeout(Duration::from_secs(180), async {
        for _ in 0..5 {
            let connection = dial.dial().await.unwrap();
            drop(connection);
        }
    })
    .await
    .unwrap();
    assert_eq!(w.identities.load(Ordering::SeqCst), 1);
    assert_eq!(w.builds.load(Ordering::SeqCst), 1);
}
#[tokio::test(flavor = "multi_thread")]
async fn first_dial_failure_does_not_panic() {
    let w = World::new().await;
    let mut dial = w.dialer();
    w.identity_fails.store(true, Ordering::SeqCst);
    assert!(matches!(dial.dial().await, Err(DialError::Environment(_))));
    assert_eq!(w.builds.load(Ordering::SeqCst), 0);
    w.identity_fails.store(false, Ordering::SeqCst);
    timeout(WAIT, dial.dial()).await.unwrap().unwrap();
    assert_eq!(w.identities.load(Ordering::SeqCst), 2);
    assert_eq!(w.builds.load(Ordering::SeqCst), 1);
}
/// 发布构建（不开 dev）里桌面客户端的真正拨号器就是 Launcher：编译期定的，dev 构建里没有这个类型等式。
#[cfg(not(feature = "dev"))]
#[test]
fn release_dialer_is_launcher() {
    use iwork_client_core::DesktopDialer;
    use iwork_client_core::launcher::{DetachedSpawn, IpcConnect, Launcher};
    fn same(d: DesktopDialer) -> Launcher<IpcConnect, DetachedSpawn> {
        d
    }
    let _ = same;
}

/// dev 构建：真正的拨号器是 DirectDialer（不拉起后台）；设了 IWORK_DEV_ENDPOINT 时连那个假后台、走开发信任。
#[cfg(feature = "dev")]
#[tokio::test(flavor = "multi_thread")]
async fn dev_endpoint_uses_direct_dialer() {
    use iwork_client_core::{DesktopDialer, DesktopParts};
    fn same(d: DesktopDialer) -> DirectDialer {
        d
    }
    let _ = same;
    let w = World::new().await;
    let socket = match LocalEndpoint::in_run_dir(&w.run_dir).unwrap().endpoint() {
        iwork_ipc::transport::Endpoint::Unix(p) => p.clone(),
        other => panic!("{other:?}"),
    };
    // SAFETY：本测试文件里只有这一条读写这个变量
    unsafe { std::env::set_var("IWORK_DEV_ENDPOINT", &socket) };
    let mut dialer = AppDialer::new(DesktopParts::new("test"));
    assert!(dialer.dial().await.is_ok(), "连上假后台");
}
