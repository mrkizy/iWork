//! ipc 热路径基准（T03 方案第 6 节）。`cargo bench -p iwork-bench --bench ipc`。
//!
//! 全部跑在进程内传输上，量的是 ipc 自身（编码、入队、写、解码、交接），不含存储读取（归 T02）与真实 socket。
//! `IWORK_BENCH_FANOUT_SECS` 调推送扇出与慢消费者对照的时长（默认 10 秒，方案的设定）。
//! `IWORK_BENCH_SLOW_CONSUMER_CONTROL_PAUSE_MS` 只给 `scripts/check-ipc-bench-invalid.sh` 用：让慢消费者对照组的
//! A 读到第一条后停这么久，验证前提不成立时这一对报 INVALID、不报数。

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iwork_ipc::client::{Client, ClientConfig, Incoming, IncomingItem};
use iwork_ipc::peer::{ImageId, Manifest, PeerIdentity, SelfIdentity, SignerIdentity, UserId};
use iwork_ipc::server::{
    ChunkRefused, ConnectionContext, EventSource, Published, Publisher, ReplayPage, RequestHandler,
    RoutedEvent, Server, ServerConfig, SourceError,
};
use iwork_ipc::transport::Endpoint;
use iwork_ipc::transport::memory::{self, MemoryConnector};
use iwork_proto::pb;
use iwork_proto::routing::StreamKey;

type Log = Arc<Mutex<Vec<Arc<RoutedEvent>>>>;

#[derive(Clone)]
struct Source {
    log: Log,
}

impl EventSource for Source {
    async fn head_seq(&self) -> Result<u64, SourceError> {
        Ok(self.log.lock().unwrap().len() as u64)
    }
    fn scope_streams(&self, scope: &pb::SubscriptionScope) -> Vec<StreamKey> {
        if scope.kind.is_some() {
            vec![StreamKey::all("conversation")]
        } else {
            Vec::new()
        }
    }
    async fn replay(
        &self,
        _: &[StreamKey],
        from: u64,
        to: u64,
        limit: usize,
    ) -> Result<ReplayPage, SourceError> {
        let log = self.log.lock().unwrap();
        let events: Vec<_> = log[from as usize..to as usize]
            .iter()
            .take(limit)
            .cloned()
            .collect();
        let next_from = if events.len() == limit {
            events.last().unwrap().seq()
        } else {
            to
        };
        Ok(ReplayPage { events, next_from })
    }
    async fn snapshot(
        &self,
        scopes: &[pb::SubscriptionScope],
    ) -> Result<(pb::Snapshot, u64), SourceError> {
        let s = self.log.lock().unwrap().len() as u64;
        Ok((
            pb::Snapshot {
                results: scopes
                    .iter()
                    .map(|_| pb::QueryResult { seq: s, kind: None })
                    .collect(),
            },
            s,
        ))
    }
}

#[derive(Clone)]
struct Handler {
    log: Log,
    query_delay: Arc<Mutex<Duration>>,
}

impl RequestHandler for Handler {
    async fn handle(&self, _: &ConnectionContext, req: pb::Request) -> pb::Response {
        let s = self.log.lock().unwrap().len() as u64;
        let d = *self.query_delay.lock().unwrap();
        if !d.is_zero() {
            tokio::time::sleep(d).await;
        }
        pb::Response {
            request_id: req.request_id,
            body: Some(pb::response::Body::Result(pb::QueryResult {
                seq: s,
                kind: None,
            })),
        }
    }
    async fn chunk(&self, _: &ConnectionContext, _: pb::Chunk) -> Result<(), ChunkRefused> {
        Ok(())
    }
    async fn connection_closed(&self, _: &ConnectionContext) {}
}

fn identity(img: u8) -> PeerIdentity {
    PeerIdentity {
        pid: 1,
        user: UserId::Uid(1),
        exe: Some(PathBuf::from("/i/x")),
        signer: SignerIdentity::Image(ImageId::Sha256([img; 32])),
    }
}

fn own(img: u8) -> SelfIdentity {
    let entries = format!(
        "\"{}\",\"{}\"",
        ImageId::Sha256([1; 32]),
        ImageId::Sha256([2; 32])
    );
    SelfIdentity {
        user: UserId::Uid(1),
        signer: SignerIdentity::Image(ImageId::Sha256([img; 32])),
        exe_dir: PathBuf::from("/i"),
        manifest: Some(
            Manifest::parse(&format!(
                r#"{{"manifest_version":1,"app_version":"0","binaries":{{"x":[{entries}]}}}}"#
            ))
            .unwrap(),
        ),
    }
}

struct Bench {
    log: Log,
    handler: Handler,
    publisher: Publisher,
    connector: MemoryConnector,
    endpoint: Endpoint,
}

impl Bench {
    fn start() -> Bench {
        Bench::start_with(ServerConfig::new("bench"))
    }

    fn start_with(cfg: ServerConfig) -> Bench {
        let log: Log = Arc::default();
        let handler = Handler {
            log: log.clone(),
            query_delay: Arc::default(),
        };
        let (server, publisher) =
            Server::new(cfg, own(1), handler.clone(), Source { log: log.clone() });
        let (listener, connector) =
            memory::endpoint("bench", identity(2), Arc::new(|_| identity(1)));
        tokio::spawn(server.serve(listener, tokio_util::sync::CancellationToken::new()));
        Bench {
            log,
            handler,
            publisher,
            connector,
            endpoint: Endpoint::Memory("bench".into()),
        }
    }

    async fn connect(&self) -> (Client, Incoming) {
        self.connect_with(ClientConfig::new(pb::ClientKind::Desktop, "bench"))
            .await
    }

    async fn connect_with(&self, cfg: ClientConfig) -> (Client, Incoming) {
        Client::connect(&self.connector, &self.endpoint, &own(2), cfg)
            .await
            .unwrap()
    }

    /// 先提交后发布，与 daemon 的写线程一样。只提交不发布不行：`serve` 启动时读 head 作发布水位基线，
    /// 它若先于这些提交读到 0，快照交接会一直等一个不会发布的 seq，10 秒后按 PublishStalled 关连接。
    fn commit_published(&self, size: usize) {
        let e = self.commit(size);
        self.publisher.publish(Published::Persisted(e));
    }

    /// 提交一条约 `size` 字节的事件（不发布）。
    fn commit(&self, size: usize) -> Arc<RoutedEvent> {
        let mut log = self.log.lock().unwrap();
        let e = Arc::new(RoutedEvent::new(
            pb::PersistedEvent {
                seq: log.len() as u64 + 1,
                actor: "x".repeat(size),
                ..Default::default()
            },
            vec![StreamKey::one("conversation", "c1")],
        ));
        log.push(e.clone());
        e
    }
}

#[expect(deprecated, reason = "与原协议压力基准保持同一组帧")]
fn scope() -> pb::SubscriptionScope {
    pb::SubscriptionScope {
        kind: Some(pb::subscription_scope::Kind::Conversation(
            pb::ConversationScope {
                conversation_id: "c1".into(),
            },
        )),
    }
}

fn pct(v: &mut [Duration], p: usize) -> Duration {
    v.sort();
    v[(v.len() * p / 100).min(v.len() - 1)]
}

fn report(name: &str, v: &mut [Duration]) {
    let (p50, p95, p99) = (pct(v, 50), pct(v, 95), pct(v, 99));
    println!(
        "{name:<44} n={:<6} P50={p50:>10.1?} P95={p95:>10.1?} P99={p99:>10.1?}",
        v.len()
    );
}

async fn subscribed(inc: &mut Incoming) {
    loop {
        if let Some(IncomingItem::Subscribed { .. }) = inc.next().await {
            return;
        }
    }
}

async fn connect_handshake_latency() {
    let b = Bench::start();
    let mut v = Vec::new();
    for _ in 0..500 {
        let t = Instant::now();
        let (c, _i) = b.connect().await;
        v.push(t.elapsed());
        drop(c);
    }
    report("connect_handshake_latency（内存传输）", &mut v);
}

/// 1600 事件 / 秒（16 成员 × 100 片），publish 到客户端解出的延迟。
async fn ipc_publish_fanout(conns: usize, secs: u64) {
    let b = Bench::start();
    let sent: Arc<Mutex<Vec<Instant>>> = Arc::default();
    let total = 1600 * secs;
    let mut readers = Vec::new();
    for _ in 0..conns {
        let (c, mut inc) = b.connect().await;
        c.subscribe(1, scope(), 0).await.unwrap();
        subscribed(&mut inc).await;
        let sent = sent.clone();
        readers.push(tokio::spawn(async move {
            let _keep = c;
            let mut lat = Vec::with_capacity(total as usize);
            while (lat.len() as u64) < total {
                if let Some(IncomingItem::Event(e)) = inc.next().await
                    && let Some(pb::event::Body::Persisted(p)) = &e.body
                {
                    let t0 = sent.lock().unwrap()[p.seq as usize - 1];
                    lat.push(t0.elapsed());
                }
            }
            lat
        }));
    }
    // 存储写线程：普通线程里按节拍调 publish（publish 是同步、非阻塞的）。
    let (log, publisher, sent2) = (b.log.clone(), b.publisher.clone(), sent.clone());
    let writer = std::thread::spawn(move || {
        let start = Instant::now();
        for i in 0..total {
            let e = {
                let mut l = log.lock().unwrap();
                let e = Arc::new(RoutedEvent::new(
                    pb::PersistedEvent {
                        seq: l.len() as u64 + 1,
                        actor: "x".repeat(200),
                        ..Default::default()
                    },
                    vec![StreamKey::one("conversation", "c1")],
                ));
                l.push(e.clone());
                e
            };
            sent2.lock().unwrap().push(Instant::now());
            publisher.publish(Published::Persisted(e));
            let due = start + Duration::from_micros(625 * (i + 1));
            if let Some(w) = due.checked_duration_since(Instant::now()) {
                std::thread::sleep(w);
            }
        }
    });
    let mut all = Vec::new();
    for r in readers {
        all.extend(r.await.unwrap());
    }
    writer.join().unwrap();
    report(
        &format!("ipc_publish_fanout（{conns} 条连接，1600/s × {secs}s）"),
        &mut all,
    );
}

/// 慢消费者对照里 A 的结局。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AEnd {
    /// 收齐了全部事件
    Received,
    /// 被服务端关了
    Closed,
    /// 没收齐，也没被关
    Open,
}

/// 一组慢消费者对照的结果：B 的推送延迟和 A 的结局。
struct SlowConsumerRun {
    b_latency: Vec<Duration>,
    a_end: AEnd,
}

/// 这一对对照的前提哪里不成立（空 = 成立）：对照组的 A 要收齐，停读组的 A 要被关。
/// 前提不成立时两组的条件不是「A 在读」对「A 停读、被关」，B 的延迟没有可比性。
fn slow_consumer_invalid(control: AEnd, stalled: AEnd) -> Vec<String> {
    let mut reasons = Vec::new();
    if control != AEnd::Received {
        reasons.push(format!("对照组 A 没收齐（{control:?}）"));
    }
    if stalled != AEnd::Closed {
        reasons.push(format!("停读组 A 没被关（{stalled:?}）"));
    }
    reasons
}

/// 前提成立才报两组 B 的延迟；不成立只打印一行 INVALID 和原因，这一对不报 P50/P95/P99。不 panic、照常退出 0。
fn report_slow_consumer(mut control: SlowConsumerRun, mut stalled: SlowConsumerRun) {
    let reasons = slow_consumer_invalid(control.a_end, stalled.a_end);
    if !reasons.is_empty() {
        println!(
            "ipc_slow_consumer INVALID：{}（这一对不报延迟）",
            reasons.join("；")
        );
        return;
    }
    report(
        "ipc_slow_consumer（A 在读，B 的延迟）",
        &mut control.b_latency,
    );
    report(
        "ipc_slow_consumer（A 停止读被关，B 的延迟）",
        &mut stalled.b_latency,
    );
}

/// 慢消费者对照（T03 方案 S6，P95 < 5ms 的阈值在这里量）：A、B 两条连接订阅同一范围，写线程按 1600/s 发布，
/// 量 B 的推送延迟。`a_stalled` 为 false 时 A 也持续读（对照组），为 true 时 A 订阅后一直不读。两组同条件：
/// 预算和集成测试 `slow_consumer` 一样调小（服务端 256KiB / 保底 32KiB，客户端收件 64KiB），让停读的 A 在
/// 几秒内堆满、被服务端按 QueueFull 关掉，量的是「A 堆满到被关的整个过程」里 B 受没受影响。
/// `control_pause`：对照组的 A 读到第一条后停这么久（只给 INVALID 的检查脚本用，平时为零）。
async fn ipc_slow_consumer(a_stalled: bool, secs: u64, control_pause: Duration) -> SlowConsumerRun {
    let mut cfg = ServerConfig::new("bench");
    cfg.budget_limit = 256 * 1024;
    cfg.replay_reserve = 32 * 1024;
    let b = Bench::start_with(cfg);
    let client_cfg = || {
        let mut c = ClientConfig::new(pb::ClientKind::Desktop, "bench");
        c.incoming_limit = 64 * 1024;
        c
    };
    let sent: Arc<Mutex<Vec<Instant>>> = Arc::default();
    let total = 1600 * secs;
    let (a, mut a_inc) = b.connect_with(client_cfg()).await;
    a.subscribe(1, scope(), 0).await.unwrap();
    subscribed(&mut a_inc).await;
    let (bc, mut b_inc) = b.connect_with(client_cfg()).await;
    bc.subscribe(1, scope(), 0).await.unwrap();
    subscribed(&mut b_inc).await;
    // A：对照组持续读到收齐或被关；停读组先原样留着，发布结束后再看它是不是被关了
    let a_reader = if a_stalled {
        Err((a, a_inc))
    } else {
        Ok(tokio::spawn(async move {
            let _keep = a;
            let mut n = 0u64;
            while n < total {
                match a_inc.next().await {
                    Some(IncomingItem::Event(_)) => {
                        n += 1;
                        if n == 1 && !control_pause.is_zero() {
                            tokio::time::sleep(control_pause).await;
                        }
                    }
                    Some(IncomingItem::Closed(_)) | None => return AEnd::Closed,
                    Some(_) => {}
                }
            }
            AEnd::Received
        }))
    };
    let b_reader = {
        let sent = sent.clone();
        tokio::spawn(async move {
            let _keep = bc;
            let mut lat = Vec::with_capacity(total as usize);
            while (lat.len() as u64) < total {
                match b_inc.next().await {
                    Some(IncomingItem::Event(e)) => {
                        if let Some(pb::event::Body::Persisted(p)) = &e.body {
                            let t0 = sent.lock().unwrap()[p.seq as usize - 1];
                            lat.push(t0.elapsed());
                        }
                    }
                    Some(IncomingItem::Closed(r)) => panic!("B 被关了：{r:?}"),
                    None => panic!("B 的收件流结束了"),
                    Some(_) => {}
                }
            }
            lat
        })
    };
    let (log, publisher, sent2) = (b.log.clone(), b.publisher.clone(), sent.clone());
    let writer = std::thread::spawn(move || {
        let start = Instant::now();
        for i in 0..total {
            let e = {
                let mut l = log.lock().unwrap();
                let e = Arc::new(RoutedEvent::new(
                    pb::PersistedEvent {
                        seq: l.len() as u64 + 1,
                        actor: "x".repeat(200),
                        ..Default::default()
                    },
                    vec![StreamKey::one("conversation", "c1")],
                ));
                l.push(e.clone());
                e
            };
            sent2.lock().unwrap().push(Instant::now());
            publisher.publish(Published::Persisted(e));
            let due = start + Duration::from_micros(625 * (i + 1));
            if let Some(w) = due.checked_duration_since(Instant::now()) {
                std::thread::sleep(w);
            }
        }
    });
    let b_latency = b_reader.await.unwrap();
    writer.join().unwrap();
    let a_end = match a_reader {
        Ok(r) => r.await.unwrap(),
        Err((a, mut a_inc)) => {
            // 停读组：现在才读 A，看排着的事件后面是不是 Closed
            let closed = loop {
                match tokio::time::timeout(Duration::from_secs(5), a_inc.next()).await {
                    Ok(Some(IncomingItem::Closed(_))) | Ok(None) => break true,
                    Ok(Some(_)) => {}
                    Err(_) => break false,
                }
            };
            drop(a);
            if closed { AEnd::Closed } else { AEnd::Open }
        }
    };
    SlowConsumerRun { b_latency, a_end }
}

async fn ipc_replay_10k() {
    let b = Bench::start();
    for _ in 0..10_000 {
        b.commit_published(200);
    }
    let mut v = Vec::new();
    for _ in 0..20 {
        let (c, mut inc) = b.connect().await;
        let t = Instant::now();
        c.subscribe(1, scope(), 1).await.unwrap();
        let mut n = 0;
        while n < 9_999 {
            if let Some(IncomingItem::Event(_)) = inc.next().await {
                n += 1;
            }
        }
        v.push(t.elapsed());
    }
    report("ipc_replay_10k（续传 9 999 条，每条约 200B）", &mut v);
}

async fn ipc_scope_change_snapshot() {
    let b = Bench::start();
    for _ in 0..1000 {
        b.commit_published(200);
    }
    let (c, mut inc) = b.connect().await;
    let mut v = Vec::new();
    for i in 0..500u32 {
        let t = Instant::now();
        c.subscribe(i % 6 + 1, scope(), 0).await.unwrap();
        subscribed(&mut inc).await;
        v.push(t.elapsed());
    }
    report("ipc_scope_change_snapshot（Subscribe→Subscribed）", &mut v);
}

/// 交接期间事件只进缓冲：量查询在飞时事件的额外延迟（预期 ≈ 查询时长）。
#[expect(deprecated, reason = "与原协议压力基准保持同一组帧")]
async fn ipc_view_query_handover(query_ms: u64) {
    let b = Bench::start();
    *b.handler.query_delay.lock().unwrap() = Duration::from_millis(query_ms);
    let (c, mut inc) = b.connect().await;
    c.subscribe(1, scope(), 0).await.unwrap();
    subscribed(&mut inc).await;
    let c = Arc::new(c);
    let sent: Arc<Mutex<Vec<Instant>>> = Arc::default();
    let rounds = 20u64;
    let per_round = 40u64;
    let total = rounds * per_round;
    let counter = Arc::new(AtomicU64::new(0));
    let reader = {
        let (sent, counter) = (sent.clone(), counter.clone());
        tokio::spawn(async move {
            let mut lat = Vec::new();
            while counter.load(Ordering::SeqCst) < total {
                match inc.next().await {
                    Some(IncomingItem::Event(e)) => {
                        let Some(pb::event::Body::Persisted(p)) = &e.body else {
                            continue;
                        };
                        lat.push(sent.lock().unwrap()[p.seq as usize - 1].elapsed());
                        counter.fetch_add(1, Ordering::SeqCst);
                    }
                    Some(_) => {}
                    None => break,
                }
            }
            lat
        })
    };
    for _ in 0..rounds {
        let q = {
            let c = c.clone();
            tokio::spawn(async move {
                c.view_query(pb::Query {
                    kind: Some(pb::query::Kind::GetConversation(
                        pb::GetConversation::default(),
                    )),
                })
                .await
            })
        };
        for _ in 0..per_round {
            let e = b.commit(200);
            sent.lock().unwrap().push(Instant::now());
            b.publisher.publish(Published::Persisted(e));
            tokio::time::sleep(Duration::from_micros(625)).await;
        }
        q.await.unwrap().unwrap();
    }
    let mut lat = reader.await.unwrap();
    report(
        &format!("ipc_view_query_handover（查询 {query_ms}ms 在飞）"),
        &mut lat,
    );
}

fn main() {
    let secs = std::env::var("IWORK_BENCH_FANOUT_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10);
    let control_pause = Duration::from_millis(
        std::env::var("IWORK_BENCH_SLOW_CONSUMER_CONTROL_PAUSE_MS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
    );
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        connect_handshake_latency().await;
        ipc_publish_fanout(1, secs).await;
        ipc_publish_fanout(4, secs).await;
        let control = ipc_slow_consumer(false, secs, control_pause).await;
        let stalled = ipc_slow_consumer(true, secs, Duration::ZERO).await;
        report_slow_consumer(control, stalled);
        ipc_replay_10k().await;
        ipc_scope_change_snapshot().await;
        ipc_view_query_handover(5).await;
        ipc_view_query_handover(50).await;
    });
}
