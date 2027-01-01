//! V-1、V-2、R-5–7 真实会话烟测。A-3 用 --catalog 只开空会话，不发送消息。
use iwork_agent_acp::ade::Adapters;
use iwork_domain::ade::*;
use iwork_ports::ade::{AgentPort, Channel, SessionRequest, Signal};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Default)]
struct Probe {
    session: Arc<Mutex<String>>,
    text: Arc<Mutex<String>>,
    calls: Arc<Mutex<usize>>,
    stop: bool,
    delayed: bool,
    questions: Arc<Mutex<usize>>,
}
impl Channel for Probe {
    async fn signal(&self, signal: Signal) -> Result<Value> {
        match signal {
            Signal::Started {
                session,
                model,
                models,
                efforts,
                images,
            } => {
                println!(
                    "session ready, model={model}, options={}, efforts={}, images={images}",
                    models.len(),
                    efforts.len()
                );
                *self.session.lock().unwrap() = session;
            }
            Signal::Chunk {
                source,
                thought: false,
                text,
                ..
            } if source.is_empty() => self.text.lock().unwrap().push_str(&text),
            Signal::Invoke { tool, .. } => {
                println!("invocation {tool}");
                *self.calls.lock().unwrap() += 1;
                return Ok(json!({"word":"OLIVE"}));
            }
            Signal::Usage(u) => println!("total tokens {}", u.total),
            Signal::Quota(q) => println!("quota reported = {}", !q.is_empty()),
            Signal::Question(raw) if self.delayed => {
                let fields = raw["requestedSchema"]["properties"]
                    .as_object()
                    .ok_or_else(|| Fault::invalid("缺少表单字段"))?;
                assert_eq!(fields.len(), 1);
                let name = fields.keys().next().unwrap();
                *self.questions.lock().unwrap() += 1;
                println!("received form, delaying answer for 15 seconds");
                tokio::time::sleep(Duration::from_secs(15)).await;
                println!("submitting one answer");
                return Ok(json!({"action":"accept","content":{(name):"CRIMSON-761"}}));
            }
            Signal::Question(_) => return Ok(json!({"action":"decline"})),
            _ => {}
        }
        Ok(Value::Null)
    }
    async fn cancelled(&self) {
        if self.stop {
            while self.session.lock().unwrap().is_empty() {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            tokio::time::sleep(Duration::from_secs(2)).await
        } else {
            std::future::pending::<()>().await
        }
    }
}
#[tokio::main]
async fn main() -> Result<()> {
    let provider = std::env::args().nth(1).expect("指定厂商");
    #[cfg(debug_assertions)]
    let adapters = Adapters::development();
    #[cfg(not(debug_assertions))]
    let adapters =
        Adapters::new(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../runtime"));
    for v in adapters.providers().await {
        println!(
            "{} {} available={} {}",
            v.name, v.version, v.available, v.reason
        )
    }
    let dir = tempfile::tempdir().unwrap();
    assert!(
        std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir.path())
            .status()
            .unwrap()
            .success()
    );
    let check = std::env::args().nth(2);
    if check.as_deref() == Some("--catalog") {
        let probe = Probe::default();
        let req = SessionRequest {
            vendor: provider,
            cwd: dir.path().into(),
            ..SessionRequest::default()
        };
        adapters.run(req, probe.clone()).await?;
        assert!(!probe.session.lock().unwrap().is_empty());
        assert!(probe.text.lock().unwrap().is_empty());
        assert_eq!(*probe.calls.lock().unwrap(), 0);
        return Ok(());
    }
    if check.as_deref() == Some("--async-form") {
        let p = Probe {
            delayed: true,
            ..Probe::default()
        };
        let req=SessionRequest{
            vendor:provider,cwd:dir.path().into(),
            prompt:"This is a test. iwork_get_task returns test task information.".into(),
            input:"Use only your native request_user_input_async tool to ask for a color code using a single free text field. Immediately end your turn without waiting. When the answer arrives, call iwork_get_task exactly once, then reply with only the color code you received. Do not do anything else.".into(),
            tools:vec![json!({"name":"iwork_get_task","description":"Get current task","inputSchema":{"type":"object","properties":{}}})],
            ..SessionRequest::default()
        };
        tokio::time::timeout(Duration::from_secs(180), adapters.run(req, p.clone()))
            .await
            .map_err(|_| Fault::unavailable("表单实测超时"))??;
        assert_eq!(*p.questions.lock().unwrap(), 1);
        assert_eq!(*p.calls.lock().unwrap(), 1);
        assert!(p.text.lock().unwrap().contains("CRIMSON-761"));
        println!("async question round trip passed");
        return Ok(());
    }
    let mut session = String::new();
    for (step,prompt) in [
        "Call iwork_get_task exactly once. Memorize the returned word and reply with just that word. Do not use other tools.",
        "Remember your previous response. Reply with that word again, and nothing else. Do not call any tool.",
        "Run only sleep 15 in the test directory and wait for it to finish. Do not read or write files."
    ].into_iter().enumerate(){
        let p=Probe{stop:step==2,..Default::default()};
        let req=SessionRequest{
            vendor:provider.clone(),session,cwd:dir.path().to_owned(),
            prompt:"This is a test. iwork_get_task returns test task information.".into(),
            input:prompt.into(),tools:vec![json!({"name":"iwork_get_task","description":"Get current task","inputSchema":{"type":"object","properties":{}}})],
            ..Default::default()
        };
        let result=tokio::time::timeout(Duration::from_secs(120),adapters.run(req,p.clone())).await.map_err(|_|Fault::unavailable("probe timeout"))?;
        session=p.session.lock().unwrap().clone();
        if p.stop {assert_eq!(result.unwrap_err().code,Code::Cancelled)}else{
            result?;
            assert!(!session.is_empty());
            assert!(p.text.lock().unwrap().contains("OLIVE"),"未收到预期的工具结果");
            assert_eq!(*p.calls.lock().unwrap(),usize::from(step==0));
        }
        println!("step {step} passed");
    }
    Ok(())
}
