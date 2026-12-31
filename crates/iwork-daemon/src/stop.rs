use iwork_ipc::rendezvous::StopReason;
/// 停机请求的开关：任何一方（信号、`ShutdownDaemon`、安装检查、开发构建的触发器）都可以请求，第一次的原因生效。
#[derive(Clone)]
pub struct StopSwitch(tokio::sync::watch::Sender<Option<StopReason>>);

impl StopSwitch {
    pub fn new() -> Self {
        Self(tokio::sync::watch::Sender::new(None))
    }

    /// 请求停机。已经有人请求过时不改原因，返回 `false`。
    pub fn request(&self, reason: StopReason) -> bool {
        self.0.send_if_modified(|r| {
            if r.is_some() {
                return false;
            }
            *r = Some(reason);
            true
        })
    }

    #[cfg(test)]
    pub fn requested(&self) -> Option<StopReason> {
        *self.0.borrow()
    }

    /// 等到有人请求停机。
    pub async fn wait(&self) -> StopReason {
        let mut rx = self.0.subscribe();
        let r = rx
            .wait_for(Option::is_some)
            .await
            .expect("发送端就在 self 里，不会被丢弃");
        r.expect("wait_for 保证是 Some")
    }
}

impl Default for StopSwitch {
    fn default() -> Self {
        Self::new()
    }
}
