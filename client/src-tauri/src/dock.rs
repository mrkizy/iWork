//! 待答复角标。macOS 的 Dock 由主线程更新，Linux 的窗口使用桌面协议并同步标题。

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

    /// 应用在前台时系统不跳。
    pub fn request_attention() {
        let Some(app) = app() else { return };
        app.requestUserAttention(NSRequestUserAttentionType::InformationalRequest);
    }
}

#[cfg(target_os = "macos")]
pub fn update(app: &tauri::AppHandle, old: usize, count: usize) -> Result<(), String> {
    app.run_on_main_thread(move || {
        let label = (count > 0).then(|| count.to_string());
        imp::set_badge(label.as_deref());
        if count > old {
            imp::request_attention();
        }
    })
    .map_err(|e| e.to_string())
}

#[cfg(any(target_os = "linux", test))]
fn title(count: usize) -> String {
    if count == 0 {
        "iWork".to_owned()
    } else {
        format!("({count}) iWork")
    }
}

#[cfg(target_os = "linux")]
pub fn update(app: &tauri::AppHandle, old: usize, count: usize) -> Result<(), String> {
    use tauri::{Manager, UserAttentionType};
    let window = app
        .get_webview_window(super::MAIN)
        .ok_or_else(|| "主窗口不可用".to_owned())?;
    window.set_title(&title(count)).map_err(|e| e.to_string())?;
    window
        .set_badge_count((count > 0).then_some(count as i64))
        .map_err(|e| e.to_string())?;
    if count > old {
        window
            .request_user_attention(Some(UserAttentionType::Informational))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn update(_app: &tauri::AppHandle, _old: usize, _count: usize) -> Result<(), String> {
    Err("当前平台不支持应用角标".to_owned())
}

#[test]
fn linux_titles_show_pending_only_while_positive() {
    assert_eq!(title(428), "(428) iWork");
    assert_eq!(title(1), "(1) iWork");
    assert_eq!(title(0), "iWork");
}
