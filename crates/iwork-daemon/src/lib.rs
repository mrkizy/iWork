//! 本机任务后台。安装校验、单实例锁、日志和 IPC 沿用现有基础设施。
pub mod ade;
pub mod args;
pub mod exit;
pub mod install;
pub mod instance;
pub mod logging;
pub mod status;
pub use ade::run;
