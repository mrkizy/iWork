//! 桌面壳通过经身份校验的连接使用任务后台。
pub mod ade;
#[cfg(target_os = "linux")]
pub mod desktop_env;
pub mod launcher;
pub mod logging;
pub mod session {
    pub mod dial;
}
pub mod store {
    #[derive(Debug, Clone, PartialEq, Eq, Default)]
    pub struct Diagnostics {
        pub reason: String,
        pub lines: Vec<(String, String)>,
        pub newer_schema: bool,
    }
}
pub use session::dial::{
    AppDialer, DesktopDialer, DesktopParts, DialError, Dialer, DialerParts, DirectDialer,
};
