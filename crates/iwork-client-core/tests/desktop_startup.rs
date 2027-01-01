//! 在独立进程的 Unix socket 上观察首次握手、页面重载和失败重试。
#![cfg(all(unix, feature = "dev"))]

mod support;

use iwork_client_core::ade::Desktop;
use std::process::{Command, Stdio};
use std::time::Duration;
use support::FakeDaemon;
use tokio::sync::mpsc;

const CHILD: &str = "IWORK_STARTUP_CASE";

fn check(case: &str) {
    let tmp = tempfile::Builder::new()
        .prefix("iws-")
        .tempdir_in("/tmp")
        .unwrap();
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "startup_child", "--nocapture"])
        .env(CHILD, case)
        .env("IWORK_DEV_ENDPOINT", tmp.path().join("d.sock"))
        .env("IWORK_DATA_DIR", tmp.path().join("data"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn fr12_first_attach_consumes_the_handshake_but_reads_a_fresh_snapshot() {
    check("warm");
}

#[test]
fn fr12_abandoned_window_does_not_query_or_block_the_next_window() {
    check("abandoned");
}

#[test]
fn fr12_initial_failure_is_reported_and_retried() {
    check("retry");
}

#[test]
fn fr12_reloading_retires_the_previous_page_before_handoff() {
    check("reload");
}

#[tokio::test]
async fn startup_child() {
    let Ok(case) = std::env::var(CHILD) else {
        return;
    };
    tokio::time::timeout(Duration::from_secs(25), async {
        let endpoint = std::path::PathBuf::from(std::env::var_os("IWORK_DEV_ENDPOINT").unwrap());
        let desktop = Desktop::default();
        if case == "retry" {
            // 连接失败后才启动对端，确保即使后台恢复，首次诊断也不会被丢掉。
            desktop.prepare().await;
        }
        let server = FakeDaemon::start(endpoint.clone()).await.unwrap();
        if case == "abandoned" {
            let abandoned = Desktop::default();
            abandoned.prepare().await;
            assert!(abandoned.query("board", "", 0, "").await.is_err());
            drop(abandoned);
        }
        if case == "warm" {
            tokio::join!(desktop.prepare(), desktop.prepare());
            // 移除监听名字。只有已握手的连接能取到第一份快照。
            std::fs::remove_file(&endpoint).unwrap();
        }
        assert_eq!(server.requests(), 0);
        assert!(desktop.query("board", "", 0, "").await.is_err());
        let (tx, mut rx) = mpsc::unbounded_channel();
        let client = desktop.clone();
        let reader =
            tokio::spawn(async move { client.attach(move |patch| tx.send(patch).is_ok()).await });
        if case == "retry" {
            let error = rx.recv().await.unwrap();
            assert!(!error.diagnostic.is_empty());
            assert!(error.snapshot_json.is_empty());
        }
        let first = rx.recv().await.unwrap();
        assert_eq!(&first.snapshot_json[..], b"{}");
        assert_eq!(server.requests(), 1);
        desktop.prepare().await;
        assert_eq!(&desktop.query("board", "", 0, "").await.unwrap(), b"{}");
        assert_eq!(server.requests(), 2);
        if case == "reload" {
            desktop
                .attach(|frame| {
                    assert_eq!(&frame.snapshot_json[..], b"{}");
                    false
                })
                .await;
            reader.await.unwrap();
            assert!(rx.recv().await.is_none());
            assert!(desktop.query("board", "", 0, "").await.is_err());
            assert_eq!(server.requests(), 3);
        } else {
            reader.abort();
        }
    })
    .await
    .expect("连接准备或重载卡住");
}
