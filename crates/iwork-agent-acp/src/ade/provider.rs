use crate::process::RuntimeLaunch;
use iwork_domain::ade::*;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio::time::timeout;

#[derive(Clone, Copy)]
pub struct Vendor {
    pub id: &'static str,
    pub name: &'static str,
    pub mode: &'static str,
    pub effort: &'static str,
    pub adapter: &'static str,
    pub version: &'static str,
    pub cli_var: &'static str,
    pub minimum: [u32; 3],
    // 清空后台列表后，原厂可能不经新提示主动开一轮回报。
    pub autonomous_results: bool,
    auth: &'static [&'static str],
}

pub const VENDORS: [Vendor; 2] = [
    Vendor {
        id: "claude",
        name: "Claude Code",
        mode: "bypassPermissions",
        effort: "effort",
        adapter: "claude-agent-acp",
        version: "0.120.1",
        cli_var: "CLAUDE_CODE_EXECUTABLE",
        minimum: [2, 1, 327],
        autonomous_results: true,
        auth: &["auth", "status", "--json"],
    },
    Vendor {
        id: "codex",
        name: "Codex",
        mode: "agent-full-access",
        effort: "reasoning_effort",
        adapter: "codex-acp",
        version: "2.18.0",
        cli_var: "CODEX_PATH",
        minimum: [0, 166, 0],
        autonomous_results: false,
        auth: &["login", "status"],
    },
];

pub fn vendor(id: &str) -> Result<Vendor> {
    VENDORS
        .iter()
        .find(|v| v.id == id)
        .copied()
        .ok_or_else(|| Fault::invalid("未知厂商"))
}

fn find_cli(name: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let mut paths: Vec<_> = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .collect();
    paths.extend([
        home.join(".local/bin"),
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        home.join(".npm-global/bin"),
    ]);
    if let Ok(versions) = std::fs::read_dir(home.join(".nvm/versions/node")) {
        let mut bins: Vec<_> = versions.flatten().map(|v| v.path().join("bin")).collect();
        bins.sort();
        paths.extend(bins.into_iter().rev());
    }
    paths
        .into_iter()
        .map(|p| p.join(name))
        .find(|p| p.is_file())
}

fn numbers(text: &str) -> Option<[u32; 3]> {
    let mut it = text
        .split_whitespace()
        .find(|s| s.chars().next().is_some_and(|c| c.is_ascii_digit()))?
        .split('.');
    Some([
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
        it.next()?.split('-').next()?.parse().ok()?,
    ])
}

#[derive(Clone)]
pub struct Adapters {
    pub root: PathBuf,
    node: PathBuf,
}

impl Adapters {
    pub fn new(root: PathBuf) -> Self {
        let node = root.join("node");
        Self { root, node }
    }
    #[cfg(debug_assertions)]
    pub fn development() -> Self {
        Self {
            root: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../runtime"),
            node: "node".into(),
        }
    }
    fn script(&self, v: Vendor) -> PathBuf {
        self.root
            .join("node_modules/@agentclientprotocol")
            .join(v.adapter)
            .join("dist/index.js")
    }
    fn extended_path(&self, program: &Path) -> Result<std::ffi::OsString> {
        let original = std::env::var_os("PATH").unwrap_or_default();
        let paths = std::env::split_paths(&original)
            .chain(program.parent().into_iter().map(Path::to_path_buf))
            .chain(
                self.node
                    .parent()
                    .filter(|p| p.is_absolute())
                    .into_iter()
                    .map(Path::to_path_buf),
            );
        std::env::join_paths(paths).map_err(|_| Fault::unavailable("厂商 CLI 路径无法使用"))
    }
    pub fn launch(&self, v: Vendor) -> Result<RuntimeLaunch> {
        let cli = find_cli(v.id).ok_or_else(|| Fault::unavailable(format!("未安装 {}", v.name)))?;
        let path = self.extended_path(&cli)?;
        let script = self.script(v);
        if !script.is_file() {
            return Err(Fault::unavailable(format!("缺少 {} 适配器", v.name)));
        }
        Ok(RuntimeLaunch {
            program: self.node.clone(),
            args: vec![script.into_os_string()],
            env: vec![
                (v.cli_var.into(), cli.into_os_string()),
                ("PATH".into(), path),
            ],
        })
    }

    pub async fn detect(&self, v: Vendor) -> Provider {
        let mut provider = Provider {
            id: v.id.into(),
            name: v.name.into(),
            ..Default::default()
        };
        match self.inspect(v, &mut provider).await {
            Ok(()) => provider.available = true,
            Err(e) => provider.reason = e.message,
        }
        provider
    }

    async fn inspect(&self, v: Vendor, provider: &mut Provider) -> Result<()> {
        let cli = find_cli(v.id).ok_or_else(|| Fault::unavailable(format!("请安装 {}", v.name)))?;
        let run = |args: &[&str]| {
            let mut cmd = Command::new(&cli);
            cmd.env("PATH", self.extended_path(&cli)?)
                .args(args)
                .kill_on_drop(true)
                .stdin(Stdio::null());
            Ok::<_, Fault>(cmd)
        };
        let version = execute(run(&["--version"])?).await?;
        let [a, b, c] = numbers(&String::from_utf8_lossy(&version.stdout))
            .ok_or_else(|| Fault::unavailable("无法识别 CLI 版本"))?;
        provider.version = format!("{a}.{b}.{c}");
        if [a, b, c] < v.minimum {
            let [x, y, z] = v.minimum;
            return Err(Fault::unavailable(format!("请升级到 {x}.{y}.{z} 或以上")));
        }
        let auth = execute(run(v.auth)?).await?;
        let logged_in = if v.id == "claude" {
            serde_json::from_slice::<serde_json::Value>(&auth.stdout)
                .ok()
                .is_some_and(|s| s["loggedIn"] == true)
        } else {
            auth.status.success()
                && [auth.stdout, auth.stderr].iter().any(|s| {
                    String::from_utf8_lossy(s)
                        .lines()
                        .any(|line| line.trim().starts_with("Logged in"))
                })
        };
        if !logged_in {
            return Err(Fault::unavailable(format!("请先在终端登录 {}", v.name)));
        }
        self.launch(v)?;
        if self.node.is_absolute() && !self.node.is_file() {
            return Err(Fault::unavailable("应用缺少内置运行环境"));
        }
        Ok(())
    }

    pub(super) async fn check_collision(&self, v: Vendor, cwd: &Path) -> Result<Option<Duration>> {
        if v.id != "codex" {
            return Ok(None);
        }
        let cli = find_cli(v.id).ok_or_else(|| Fault::unavailable("Codex 不可用"))?;
        let mut cmd = Command::new(&cli);
        cmd.current_dir(cwd)
            .env("PATH", self.extended_path(&cli)?)
            .args(["mcp", "get", "iwork"])
            .kill_on_drop(true)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let failed = |e| Fault::unavailable(format!("检测 MCP 重名失败，{e}"));
        let mut child = cmd.spawn().map_err(failed)?;
        let start = super::wake::enabled().then(std::time::Instant::now);
        if timeout(Duration::from_secs(12), child.wait())
            .await
            .map_err(|_| Fault::unavailable("检测 MCP 重名超时"))?
            .map_err(failed)?
            .success()
        {
            return Err(Fault::conflict(
                "Codex 已配置名为 iwork 的 MCP，无法挂载同名协作工具",
            ));
        }
        Ok(start.map(|time| time.elapsed()))
    }
}

async fn execute(mut cmd: Command) -> Result<std::process::Output> {
    timeout(Duration::from_secs(15), cmd.output())
        .await
        .map_err(|_| Fault::unavailable("检测运行时超时"))?
        .map_err(|e| Fault::unavailable(format!("检测运行时失败，{e}")))
}

#[test]
fn v1_versions_are_numeric_and_follow_the_wire_minimum() {
    for (v, text) in VENDORS
        .iter()
        .zip(["2.1.327 (Claude Code)", "codex-cli 0.166.0"])
    {
        assert_eq!(numbers(text), Some(v.minimum));
    }
    assert!(numbers("0.99.1").unwrap() < VENDORS[1].minimum);
    assert_eq!(numbers("unknown"), None);
}
