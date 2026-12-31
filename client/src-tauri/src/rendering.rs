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

#[cfg(target_os = "linux")]
pub(super) fn configure(window: &tauri::WebviewWindow) {
    use std::env::var_os;
    use webkit2gtk::{HardwareAccelerationPolicy, SettingsExt, WebViewExt};

    if !software_only(
        std::env::var("DISPLAY").ok().as_deref(),
        var_os("WAYLAND_DISPLAY").is_some(),
        var_os("WEBKIT_FORCE_COMPOSITING_MODE").is_some()
            || var_os("WEBKIT_DISABLE_COMPOSITING_MODE").is_some(),
        ["/dev/dri", "/dev/nvidiactl", "/dev/dxg"].map(|path| std::fs::exists(path).ok()),
    ) {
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
