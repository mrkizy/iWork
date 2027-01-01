//! Linux 客户端的进程级图形设置。桌面以外的进程仍继承用户的原始选择。
use std::env::var_os;
use std::process::{Command, id};

const FLAG: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
const OWNER: &str = "IWORK_SOFTWARE_RENDERING_PID";

/// 两项都为空时才可以写入，因而启动外部程序时只需移除这两项。
pub fn can_configure() -> bool {
    var_os(FLAG).is_none() && var_os(OWNER).is_none()
}

pub fn for_webview(cmd: &mut Command) {
    cmd.env(FLAG, "1").env(OWNER, id().to_string());
}

pub fn configured_here() -> bool {
    var_os(FLAG).is_some_and(|s| s == "1")
        && std::env::var(OWNER).is_ok_and(|s| s == id().to_string())
}

pub fn for_user(cmd: &mut Command) {
    if configured_here() {
        cmd.env_remove(FLAG).env_remove(OWNER);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v3_client_only_options_never_reach_the_daemon() {
        use std::os::unix::process::CommandExt;
        const CASE: &str = "IWORK_TEST_RENDERING";
        if let Ok(case) = std::env::var(CASE) {
            if case == "exec" {
                assert!(can_configure());
                let mut cmd = Command::new("/proc/self/exe");
                cmd.args(std::env::args_os().skip(1)).env(CASE, "client");
                for_webview(&mut cmd);
                panic!("could not re-exec: {}", cmd.exec());
            }
            let mut child = Command::new("true");
            for_user(&mut child);
            let changes = child.get_envs().collect::<Vec<_>>();
            if case == "client" {
                assert!(configured_here());
                assert_eq!(changes.len(), 2);
                assert!(changes.contains(&(FLAG.as_ref(), None)));
                assert!(changes.contains(&(OWNER.as_ref(), None)));
            } else {
                assert_eq!(can_configure(), case == "absent");
                assert!(!configured_here());
                assert!(changes.is_empty());
            }
            return;
        }
        for case in ["absent", "explicit", "disabled", "foreign", "exec"] {
            let mut cmd = Command::new(std::env::current_exe().unwrap());
            cmd.args(["--exact", std::thread::current().name().unwrap()])
                .env(CASE, case)
                .env_remove(FLAG)
                .env_remove(OWNER);
            match case {
                "explicit" => {
                    cmd.env(FLAG, "0");
                }
                "disabled" => {
                    cmd.env(FLAG, "1");
                }
                "foreign" => for_webview(&mut cmd),
                _ => {}
            }
            let out = cmd.output().unwrap();
            assert!(
                out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),
                "{case}: {out:?}"
            );
        }
    }
}
