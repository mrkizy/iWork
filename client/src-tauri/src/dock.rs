//! macOS 的 Dock 角标与跳动。
//!
//! 窗口关着（进程留在 Dock）时也要能设角标、让图标跳，所以不经窗口，直接调 NSApp。AppKit 只能在主线程上调：
//! 这里的函数都要在主线程上执行（调用方经 `AppHandle::run_on_main_thread` 转过来），不在主线程时只记日志。
//! 其他平台没有 Dock：全是空操作。

#[cfg(target_os = "macos")]
mod imp {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSRequestUserAttentionType};
    use objc2_foundation::NSString;

    fn app() -> Option<objc2::rc::Retained<NSApplication>> {
        match MainThreadMarker::new() {
            Some(mtm) => Some(NSApplication::sharedApplication(mtm)),
            None => {
                tracing::error!(target: "iwork_client", "Dock 操作不在主线程上，没做");
                None
            }
        }
    }

    /// 角标文字；`None` 清掉。
    pub fn set_badge(label: Option<&str>) {
        let Some(app) = app() else { return };
        let label = label.map(NSString::from_str);
        app.dockTile().setBadgeLabel(label.as_deref());
    }

    /// 让图标跳一次（Q15：Informational）。应用在前台时系统不跳。
    pub fn request_attention() {
        let Some(app) = app() else { return };
        app.requestUserAttention(NSRequestUserAttentionType::InformationalRequest);
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    pub fn set_badge(_label: Option<&str>) {}
    pub fn request_attention() {}
}

pub use imp::{request_attention, set_badge};
