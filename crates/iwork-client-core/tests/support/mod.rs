//! 只在连接和故障测试中使用的进程内对端。建连和订阅走正常 IPC，除读首次快照外统一拒绝。
use iwork_ipc::{
    LocalListener,
    peer::{Manifest, SelfIdentity, SignerIdentity},
    server::{
        ChunkRefused, ConnectionContext, EventSource, ReplayPage, RequestHandler, Server,
        ServerConfig, SourceError,
    },
    transport::Endpoint,
};
use iwork_proto::{pb, routing::StreamKey};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio_util::sync::CancellationToken;
struct Unit;
struct Requests(Arc<AtomicUsize>);
pub struct FakeDaemon {
    #[allow(dead_code)]
    path: PathBuf,
    stop: CancellationToken,
    requests: Arc<AtomicUsize>,
}
impl FakeDaemon {
    pub async fn start(path: PathBuf) -> std::io::Result<Self> {
        let listener = LocalListener::bind(&path)?;
        let config = ServerConfig::new("ade-unit");
        #[cfg(feature = "dev")]
        let config = ServerConfig {
            trust: iwork_ipc::peer::TrustPolicy::DevTrust,
            ..config
        };
        let requests = Arc::new(AtomicUsize::new(0));
        let (server, _) = Server::new(
            config,
            self_trusting_identity()?,
            Requests(requests.clone()),
            Unit,
        );
        let stop = CancellationToken::new();
        tokio::spawn(server.serve(listener, stop.clone()));
        Ok(Self {
            path,
            stop,
            requests,
        })
    }
    #[allow(dead_code)]
    pub fn requests(&self) -> usize {
        self.requests.load(Ordering::Relaxed)
    }
    #[allow(dead_code)]
    pub fn endpoint(&self) -> Endpoint {
        Endpoint::Unix(self.path.clone())
    }
}
impl Drop for FakeDaemon {
    fn drop(&mut self) {
        self.stop.cancel()
    }
}
impl RequestHandler for Requests {
    async fn handle(&self, _: &ConnectionContext, req: pb::Request) -> pb::Response {
        self.0.fetch_add(1, Ordering::Relaxed);
        let body = if matches!(req.body, Some(pb::request::Body::Query(pb::Query{kind: Some(pb::query::Kind::Ade(ref q)),..})) if q.operation=="board")
        {
            pb::response::Body::Result(pb::QueryResult {
                seq: 0,
                kind: Some(pb::query_result::Kind::Ade(pb::AdeResult {
                    data: b"{}".to_vec().into(),
                    more: false,
                })),
            })
        } else {
            pb::response::Body::Error(pb::Error {
                code: pb::ErrorCode::Internal as i32,
                message: "假后台：按测试设定".into(),
                details: [("reason".into(), "initialization_required".into())].into(),
                ..Default::default()
            })
        };
        pb::Response {
            request_id: req.request_id,
            body: Some(body),
        }
    }
    async fn chunk(&self, _: &ConnectionContext, _: pb::Chunk) -> Result<(), ChunkRefused> {
        Err(ChunkRefused(pb::Error::default()))
    }
    async fn connection_closed(&self, _: &ConnectionContext) {}
}
impl EventSource for Unit {
    async fn head_seq(&self) -> Result<u64, SourceError> {
        Ok(0)
    }
    fn scope_streams(&self, _: &pb::SubscriptionScope) -> Vec<StreamKey> {
        vec![StreamKey::all("ade")]
    }
    async fn replay(
        &self,
        _: &[StreamKey],
        _: u64,
        to: u64,
        _: usize,
    ) -> Result<ReplayPage, SourceError> {
        Ok(ReplayPage {
            events: vec![],
            next_from: to,
        })
    }
    async fn snapshot(
        &self,
        _: &[pb::SubscriptionScope],
    ) -> Result<(pb::Snapshot, u64), SourceError> {
        Ok((Default::default(), 0))
    }
}
pub fn self_trusting_identity() -> std::io::Result<SelfIdentity> {
    let mut own = SelfIdentity::detect().map_err(|e| std::io::Error::other(e.to_string()))?;
    if let SignerIdentity::Image(id) = &own.signer {
        let manifest = Manifest::parse(&format!(
            r#"{{"manifest_version":1,"app_version":"0.0.0-fake","binaries":{{"self":["{id}"]}}}}"#
        ))
        .map_err(|e| std::io::Error::other(e.to_string()))?;
        own.manifest = Some(manifest);
    }
    Ok(own)
}
