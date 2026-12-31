//! V-1、V-2、R-5–7 真实会话烟测。在临时仓库里测试启动、工具、加载和取消。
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
            Signal::Text(t) => self.text.lock().unwrap().push_str(&t),
            Signal::Invoke { tool, .. } => {
                println!("invocation {tool}");
                *self.calls.lock().unwrap() += 1;
                return Ok(json!({"word":"OLIVE"}));
            }
            Signal::Usage(u) => println!("total tokens {}", u.total),
            Signal::Quota(q) => println!("quota reported = {}", !q.is_empty()),
            Signal::Question(_) => return Ok(json!({"action":"decline"})),
            _ => {}
        }
        Ok(Value::Null)
    }
    async fn cancelled(&self) {
        if self.stop {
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
