use super::*;
use iwork_ipc::{peer::UserId, server::PeerSummary};

const PAGE: usize = 1024 * 1024;

fn setup(megabytes: usize) -> (tempfile::TempDir, Handler, FileRef) {
    let dir = tempfile::tempdir().unwrap();
    let files = Files(dir.path().into());
    let data = (0..megabytes)
        .flat_map(|i| std::iter::repeat_n(i as u8, PAGE))
        .collect::<Vec<_>>();
    let file = files.put("metered.ade-test", &data).unwrap();
    let (tx, _) = mpsc::channel(1);
    let handler = Handler::new(Address {
        tx,
        view: Arc::new(RwLock::new((7, Arc::new(Board::default())))),
        files,
        path: dir.path().join("unused.db"),
        root: dir.path().into(),
    });
    (dir, handler, file)
}

fn context(connection_id: u64) -> ConnectionContext {
    ConnectionContext {
        connection_id,
        session_id: String::new(),
        peer: PeerSummary {
            pid: 100,
            user: UserId::Uid(0),
        },
        client_kind: Default::default(),
        signature_checked: true,
    }
}
async fn page(h: &Handler, conn: u64, f: &FileRef, offset: usize) -> Result<pb::AdeResult> {
    let q = pb::AdeQuery {
        operation: "file".into(),
        before: offset as u64,
        keyword: serde_json::to_string(f)?,
        ..Default::default()
    };
    let req = pb::Request {
        request_id: 1,
        body: Some(pb::request::Body::Query(pb::Query {
            kind: Some(pb::query::Kind::Ade(q)),
        })),
    };
    let res = h.request(&context(conn), req).await?;
    let pb::response::Body::Result(pb::QueryResult {
        seq: 7,
        kind: Some(pb::query_result::Kind::Ade(r)),
    }) = res
    else {
        panic!("未返回对应序号的文件分片")
    };
    Ok(r)
}

#[tokio::test]
async fn a2_i9_twenty_megabytes_roundtrip_in_correct_order() {
    let (_dir, h, f) = setup(20);
    let begin = Instant::now();
    for k in 0..20 {
        let chunk = page(&h, 1, &f, k * PAGE).await.unwrap();
        assert_eq!(chunk.data.len(), PAGE);
        assert!(chunk.data.iter().all(|&v| v == k as u8));
        assert_eq!(chunk.more, k < 19);
    }
    println!(
        "pages=20 verified_bytes={} elapsed_ms={}",
        20 * PAGE,
        begin.elapsed().as_millis()
    );
}

#[tokio::test]
async fn i9_t13_verified_snapshot_only_lives_for_one_contiguous_download() {
    let (_dir, h, f) = setup(3);
    let start = page(&h, 1, &f, 0).await.unwrap();
    assert!(start.more);
    std::fs::write(h.addr.files.path(&f.sha256).unwrap(), b"damaged").unwrap();
    for k in 1..3 {
        let chunk = page(&h, 1, &f, k * PAGE).await.unwrap();
        assert!(chunk.data.iter().all(|&v| v == k as u8));
        assert_eq!(chunk.more, k < 2);
    }
    assert!(page(&h, 1, &f, 0).await.is_err());
    assert!(page(&h, 1, &f, 2 * PAGE).await.is_err());
}

#[tokio::test]
async fn a2_i9_never_use_an_unrelated_or_out_of_order_snapshot() {
    for case in 0..6 {
        let (_dir, h, mut f) = setup(3);
        let start = page(&h, 1, &f, 0).await.unwrap();
        assert!(start.more && h.downloads.occupied());
        std::fs::write(h.addr.files.path(&f.sha256).unwrap(), b"corrupt").unwrap();
        let mut conn = 1;
        let mut offset = PAGE;
        match case {
            0 => conn = 2,
            1 => f.id.push('X'),
            2 => f.size += 1,
            3 => offset *= 2,
            4 => offset = 0,
            _ => {
                h.connection_closed(&context(1)).await;
                assert!(!h.downloads.occupied());
            }
        }
        assert!(page(&h, conn, &f, offset).await.is_err());
    }
}

#[tokio::test(start_paused = true)]
async fn i9_t13_abandoned_download_expires_without_disturbing_replacement() {
    let (_dir, h, f) = setup(3);
    assert!(page(&h, 1, &f, 0).await.unwrap().more);
    tokio::time::advance(Duration::from_secs(6)).await;
    assert!(page(&h, 2, &f, 0).await.unwrap().more);
    h.connection_closed(&context(1)).await;
    tokio::time::advance(Duration::from_secs(5)).await;
    tokio::task::yield_now().await;
    assert!(h.downloads.occupied());
    tokio::time::advance(Duration::from_secs(6)).await;
    tokio::task::yield_now().await;
    assert!(!h.downloads.occupied());
}

#[tokio::test]
async fn a2_i9_invalid_offsets_small_files_and_last_page_do_not_retain_memory() {
    for megabytes in 0..=2 {
        let (_dir, h, f) = setup(megabytes);
        assert!(page(&h, 1, &f, megabytes * PAGE + 1).await.is_err());
        assert!(!h.downloads.occupied());
        let msg = page(&h, 1, &f, 0).await.unwrap();
        assert_eq!(msg.more, megabytes > 1);
        assert_eq!(msg.more, h.downloads.occupied());
        if msg.more {
            assert!(!page(&h, 1, &f, PAGE).await.unwrap().more);
        }
        assert!(!h.downloads.occupied());
    }
}
