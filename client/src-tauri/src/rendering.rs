//! 仅在本地 X11 明确缺少图形设备时避开软件模拟的 GPU 合成。
fn software_only(
    display: Option<&str>,
    wayland: bool,
    user_policy: bool,
    devices: [Option<bool>; 3],
) -> bool {
    display.is_some_and(|s| s.starts_with(':'))
        && !wayland
        && !user_policy
        && devices == [Some(false); 3]
}

fn rendering_preference(present: impl Fn(&str) -> bool) -> bool {
    [
        "WEBKIT_FORCE_COMPOSITING_MODE",
        "WEBKIT_DISABLE_COMPOSITING_MODE",
        "WEBKIT_DISABLE_DMABUF_RENDERER",
        "WEBKIT_DMABUF_RENDERER_FORCE_SHM",
        "WEBKIT_DMABUF_RENDERER_BUFFER_FORMAT",
        "WEBKIT_SKIA_ENABLE_CPU_RENDERING",
        "GDK_GL",
        "DRI_PRIME",
        "MESA_LOADER_DRIVER_OVERRIDE",
        "GALLIUM_DRIVER",
    ]
    .into_iter()
    .any(present)
}

#[cfg(target_os = "linux")]
fn prefer_software() -> bool {
    use std::env::var_os;

    software_only(
        std::env::var("DISPLAY").ok().as_deref(),
        var_os("WAYLAND_DISPLAY").is_some(),
        rendering_preference(|name| var_os(name).is_some()),
        ["/dev/dri", "/dev/nvidiactl", "/dev/dxg"].map(|path| std::fs::exists(path).ok()),
    )
}

/// 在 GTK 探测 EGL 前生效，避免对运行中的进程做不安全的环境写入。
#[cfg(target_os = "linux")]
pub(super) fn bootstrap() -> std::io::Result<()> {
    use iwork_client_core::desktop_env;
    use std::io::Write;
    use std::os::unix::process::CommandExt;
    if desktop_env::configured_here() {
        // Linux 将 /proc/self/exe 的末段当作进程名。还原包中的真实名称。
        return std::fs::File::options()
            .write(true)
            .open("/proc/self/comm")?
            .write_all(env!("CARGO_BIN_NAME").as_bytes());
    }
    if !desktop_env::can_configure() || !prefer_software() {
        return Ok(());
    }
    let mut args = std::env::args_os();
    let mut cmd = std::process::Command::new("/proc/self/exe");
    if let Some(name) = args.next() {
        cmd.arg0(name);
    }
    cmd.args(args);
    desktop_env::for_webview(&mut cmd);
    Err(cmd.exec())
}

#[cfg(target_os = "linux")]
pub(super) fn configure(window: &tauri::WebviewWindow) {
    use webkit2gtk::{HardwareAccelerationPolicy, SettingsExt, WebViewExt};

    if !iwork_client_core::desktop_env::configured_here() && !prefer_software() {
        return;
    }
    if let Err(error) = window.with_webview(|web| {
        let Some(settings) = web.inner().settings() else {
            tracing::warn!("WebKit settings unavailable");
            return;
        };
        if settings.hardware_acceleration_policy() == HardwareAccelerationPolicy::Always {
            settings.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Never);
        }
    }) {
        tracing::warn!(%error, "could not configure WebKit rendering");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn t1_self_exec_keeps_the_binary_name_and_user_environment() {
        use iwork_client_core::desktop_env;
        use std::os::unix::process::CommandExt;
        use std::process::Command;
        const CASE: &str = "IWORK_TEST_CLIENT_BOOTSTRAP";
        if std::env::var_os(CASE).is_some() {
            if !desktop_env::configured_here() {
                assert!(desktop_env::can_configure());
                let mut cmd = Command::new("/proc/self/exe");
                cmd.args(std::env::args_os().skip(1));
                desktop_env::for_webview(&mut cmd);
                panic!("could not re-exec: {}", cmd.exec());
            }
            bootstrap().unwrap();
            // 测试体位于测试线程，检查主线程的进程名。
            let name = std::fs::read_to_string("/proc/self/comm").unwrap();
            assert_eq!(name.trim(), env!("CARGO_BIN_NAME"));
            return;
        }
        let out = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", std::thread::current().name().unwrap()])
            .env(CASE, "1")
            .env_remove("WEBKIT_DISABLE_DMABUF_RENDERER")
            .env_remove("IWORK_SOFTWARE_RENDERING_PID")
            .output()
            .unwrap();
        assert!(
            out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),
            "{out:?}"
        );
    }

    #[test]
    fn t1_explicit_rendering_preferences_take_precedence() {
        assert!(!rendering_preference(|_| false));
        for selected in [
            "WEBKIT_FORCE_COMPOSITING_MODE",
            "WEBKIT_DISABLE_COMPOSITING_MODE",
            "WEBKIT_DISABLE_DMABUF_RENDERER",
            "WEBKIT_DMABUF_RENDERER_FORCE_SHM",
            "WEBKIT_DMABUF_RENDERER_BUFFER_FORMAT",
            "WEBKIT_SKIA_ENABLE_CPU_RENDERING",
            "DRI_PRIME",
            "GDK_GL",
        ] {
            assert!(rendering_preference(|key| key == selected), "{selected}");
        }
    }

    #[test]
    fn t1_virtual_display_without_graphics_avoids_software_gl() {
        assert!(software_only(Some(":90"), false, false, [Some(false); 3]));
    }

    #[test]
    fn t1_keep_the_platform_choice_for_hardware_remote_or_unknown() {
        for display in [None, Some("host:0"), Some("localhost:10.0")] {
            assert!(!software_only(display, false, false, [Some(false); 3]));
        }
        let local = Some(":0.0");
        assert!(!software_only(local, true, false, [Some(false); 3]));
        assert!(!software_only(local, false, true, [Some(false); 3]));
        for i in 0..3 {
            let mut devices = [Some(false); 3];
            for found in [Some(true), None] {
                devices[i] = found;
                assert!(!software_only(local, false, false, devices));
            }
        }
    }
}
