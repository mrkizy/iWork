//! macOS 高刷新率屏幕。仅修改当前 WebView，不向系统或用户偏好写值（ADR-0060）。
use objc2::{
    ClassType, MainThreadMarker, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool},
    sel,
};
use objc2_app_kit::NSScreen;
use objc2_foundation::{NSArray, NSString};

const PREFER_60: &str = "PreferPageRenderingUpdatesNear60FPSEnabled";

fn high_refresh_screen(mtm: MainThreadMarker) -> bool {
    if !NSScreen::class().responds_to(sel!(maximumFramesPerSecond)) {
        return false;
    }
    let screens = NSScreen::screens(mtm);
    (0..screens.count()).any(|i| screens.objectAtIndex(i).maximumFramesPerSecond() > 60)
}

// 检查非公开接口的方法签名。系统移除或更改接口时，保持原来的帧率。
fn supports_features(class: &AnyClass) -> bool {
    class
        .metaclass()
        .verify_sel::<(), *mut AnyObject>(sel!(_features))
        .is_ok()
        && class
            .verify_sel::<(Bool, &AnyObject), ()>(sel!(_setEnabled:forFeature:))
            .is_ok()
        && class
            .verify_sel::<(&AnyObject,), Bool>(sel!(_isEnabledForFeature:))
            .is_ok()
}

fn prefer_display_rate(prefs: &AnyObject) -> Option<bool> {
    let class = prefs.class();
    if !supports_features(class) {
        return None;
    }
    // SAFETY: 传入当前窗口的 WKPreferences，签名见 WKPreferencesPrivate.h。
    // 以下对象由同一 WebKit 返回，保留到设置完成。只在主线程使用。
    let features: Option<Retained<NSArray<AnyObject>>> = unsafe { msg_send![class, _features] };
    let features = features?;
    let wanted = NSString::from_str(PREFER_60);
    for index in 0..features.count() {
        let item = features.objectAtIndex(index);
        item.class()
            .verify_sel::<(), *mut AnyObject>(sel!(key))
            .ok()?;
        // SAFETY: _WKFeature.h 声明的只读 NSString *key；上面已核对方法类型。
        let key: Option<Retained<NSString>> = unsafe { msg_send![&*item, key] };
        if key.is_some_and(|name| name.isEqualToString(&wanted)) {
            // SAFETY: 同一 WKPreferences 类型枚举出的功能，先写后读核对。
            unsafe {
                let _: () = msg_send![prefs, _setEnabled: false, forFeature: &*item];
                let limited: bool = msg_send![prefs, _isEnabledForFeature: &*item];
                return Some(!limited);
            }
        }
    }
    None
}

pub(super) fn configure(window: &tauri::WebviewWindow) {
    if let Err(error) = window.with_webview(|web| {
        let Some(mtm) = MainThreadMarker::new() else {
            tracing::warn!("cannot configure display rate off the main thread");
            return;
        };
        if !high_refresh_screen(mtm) {
            return;
        }
        // SAFETY: Tauri 在这个闭包内借用主线程的 WKWebView。configuration 和
        // preferences 均为公开的非空属性，原始指针不离开闭包。
        let prefs: Retained<AnyObject> = unsafe {
            let view = &*web.inner().cast::<AnyObject>();
            let config: Retained<AnyObject> = msg_send![view, configuration];
            msg_send![&*config, preferences]
        };
        match prefer_display_rate(&prefs) {
            Some(true) => tracing::debug!("web view prefers display refresh rate"),
            Some(false) => tracing::warn!("web view retained its default frame limit"),
            None => tracing::debug!("web view uses its default display rate"),
        }
    }) {
        tracing::warn!(%error, "cannot configure web view display rate");
    }
}

#[test]
fn t1_unknown_capabilities_leave_existing_preferences_alone() {
    let other = NSString::from_str(PREFER_60);
    assert!(!supports_features(other.class()));
    assert_eq!(prefer_display_rate(&other), None);
    assert_eq!(other.to_string(), PREFER_60);
}
