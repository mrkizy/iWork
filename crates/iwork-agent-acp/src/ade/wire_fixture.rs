//! 用真实 SDK 和进程管道在握手后注入固定响应。只用于单元测试。
use super::*;
use crate::process::Pipes;
use serde_json::Value;
use std::os::fd::OwnedFd;
use std::sync::Mutex;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStderr, ChildStdin, ChildStdout};
fn pipe() -> (ChildStdout, ChildStdin) {
    let (read, write) = std::io::pipe().unwrap();
    let read = ChildStdout::from_std(OwnedFd::from(read).into()).unwrap();
    let write = ChildStdin::from_std(OwnedFd::from(write).into()).unwrap();
    (read, write)
}

#[derive(Default)]
pub(super) struct Notes(pub Mutex<Vec<Signal>>);
impl Channel for Notes {
    async fn signal(&self, s: Signal) -> Result<Value> {
        self.0.lock().unwrap().push(s);
        Ok(Value::Null)
    }
    async fn cancelled(&self) {
        std::future::pending().await
    }
}

pub(super) struct Fixture {
    pub wire: Wire,
    pub notes: Arc<Notes>,
    pub receive: tokio::io::Lines<BufReader<ChildStdout>>,
    pub send: ChildStdin,
    _writer: std::io::PipeWriter,
}

pub(super) async fn connected() -> Fixture {
    let (receive, stdin) = pipe();
    let (stdout, mut send) = pipe();
    let (read, _writer) = std::io::pipe().unwrap();
    let stderr = ChildStderr::from_std(OwnedFd::from(read).into()).unwrap();
    let notes = Arc::new(Notes::default());
    let wire = wire::connect(
        Pipes {
            stdin,
            stdout,
            stderr,
        },
        notes.clone(),
        vec![],
    )
    .await
    .unwrap();
    let mut lines = BufReader::new(receive).lines();
    let client = async {
        let handshake =
            InitializeRequest::new(ProtocolVersion::V2, Implementation::new("wire-test", "1"));
        assert!(matches!(
            wire.cx
                .send_initialize(handshake)
                .block_task()
                .await
                .unwrap(),
            InitializeOutcome::Initialized(_)
        ));
    };
    let peer = async {
        let line = lines.next_line().await.unwrap().unwrap();
        let call: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(call["method"], "initialize");
        let init = InitializeResponse::new(ProtocolVersion::V2, Implementation::new("test", "1"));
        let response = json!({"jsonrpc":"2.0","id":call["id"],"result":init});
        send.write_all(format!("{response}\n").as_bytes())
            .await
            .unwrap();
    };
    timeout(Duration::from_secs(4), async { tokio::join!(client, peer) })
        .await
        .unwrap();
    Fixture {
        wire,
        notes,
        receive: lines,
        send,
        _writer,
    }
}
