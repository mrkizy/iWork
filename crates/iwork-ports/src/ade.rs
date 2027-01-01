//! 执行、工作区与记录端口。运行时回调只携带当前会话的内容，绑定身份由宿主提供。
use iwork_domain::ade::*;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct SessionRequest {
    pub cwd: PathBuf,
    pub vendor: Id,
    pub session: Id,
    pub model: String,
    pub effort: String,
    pub prompt: String,
    pub input: String,
    /// 仅附加已在 input 中给出、经过校验的文件的副本。接收端不支持图片时仍提供原路径。
    pub images: Vec<(String, Vec<u8>)>,
    pub tools: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelChoice {
    pub id: Id,
    pub name: String,
}

#[derive(Debug, Clone)]
pub enum Signal {
    Started {
        session: Id,
        model: String,
        models: Vec<ModelChoice>,
        efforts: Vec<String>,
        images: bool,
    },
    /// 同一次执行中的消息片段。主会话用空来源，缺少消息编号时只能合并连续片段。
    Chunk {
        source: Id,
        message: Id,
        thought: bool,
        text: String,
    },
    /// 厂商报告的计划和进度。相同来源、相同编号只发新增部分。
    Plan {
        source: Id,
        message: Id,
        text: String,
    },
    Tool(String),
    /// 本轮模型明确拒收图片副本。只提示用户，不能当作运行时已接收消息。
    ImagesByPath,
    Quota(String),
    /// 未报告选项时保留上一次列表，显式空列表则撤下所有选项。
    Model {
        current: Option<Id>,
        models: Option<Vec<ModelChoice>>,
    },
    Usage(Usage),
    Invoke {
        request: Id,
        tool: String,
        args: Value,
    },
    Question(Value),
}
pub trait Channel: Send + Sync + 'static {
    fn signal(&self, signal: Signal) -> impl Future<Output = Result<Value>> + Send;
    fn cancelled(&self) -> impl Future<Output = ()> + Send;
    /// 仅在回合完全结束后调用。由调度方决定是否保留连接，返回前必须已重新分配名额。
    fn next_turn(&self) -> impl Future<Output = Result<Option<SessionRequest>>> + Send {
        std::future::ready(Ok(None))
    }
}
pub trait AgentPort: Send + Sync + 'static {
    fn providers(&self) -> impl Future<Output = Vec<Provider>> + Send;
    fn run(
        &self,
        request: SessionRequest,
        channel: impl Channel,
    ) -> impl Future<Output = Result<()>> + Send;
}

/// 工作区写操作必须串行到涉及的分支。命令失败必须报告，不能改写用户工作副本。
pub trait Workspaces: Send + Sync + 'static {
    fn capture(&self, repo: &Path) -> Result<Workspace>;
    fn prepare(&self, repo: &Path, task: &Task, parent: Option<&Task>) -> Result<Workspace>;
    fn collect(&self, repo: &Path, task: &Task, parent: Option<&Task>) -> Result<Workspace>;
    fn checkpoint(&self, task: &Task) -> Result<String>;
    fn changes(&self, task: &Task) -> Result<(String, Vec<u8>)>;
    fn integrate(&self, parent: &Task, child: &Task, checked: &str) -> Result<()>;
    fn sync_target(&self, repo: &Path, task: &Task) -> Result<String>;
    fn land(&self, repo: &Path, task: &Task, expected: &str, checked: &str) -> Result<()>;
    fn incorporated(&self, repo: &Path, task: &Task, checked: &str) -> Result<bool>;
    fn clean(&self, repo: &Path, task: &Task, drop_branch: bool) -> Result<()>;
}

#[derive(Clone, Debug)]
pub struct Commit<'a> {
    pub key: &'a str,
    pub actor: &'a str,
    pub at: Time,
    pub answer: &'a Value,
    pub previous: &'a Board,
    pub current: &'a Board,
    pub records: &'a [Record],
}
#[derive(Clone, Debug)]
pub struct Receipt {
    pub first: u64,
    pub last: u64,
    pub answer: Value,
    pub replayed: bool,
}
pub trait Journal: Send {
    fn load(&self) -> Result<Board>;
    fn receipt(&self, key: &str) -> Result<Option<Receipt>>;
    fn commit(&mut self, change: Commit<'_>) -> Result<Receipt>;
    fn history(&self, id: &str, before: u64, limit: usize) -> Result<Vec<(u64, Record)>>;
}
