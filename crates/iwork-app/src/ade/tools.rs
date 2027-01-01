//! 只公布当前身份能调用的工具。服务端按同一目录核对工具名。
use iwork_domain::ade::{MAX_BATCH, MAX_SUBJECT, MAX_TITLE};
use serde_json::{Value, json};

pub const DISPATCH_PROMPT: &str = "你是 iWork 总入口，只理解、查询和分派，不能自己开发。仅用 iwork_list_projects、iwork_search_tasks 看项目与任务索引。问哪些任务在等我时用 status=waiting_reply 查询全部待答复任务，含验收和厂商提问。用户指明项目或任务时照办。唯一合理归属直接用 iwork_create_task 建根任务或子任务，或 iwork_append_to_task 追加原话。开发、修改文件必须设 write_code=true。每次只处理当前 message_id，原话由系统填。多种合理归属用 iwork_ask_placement 列出 2–3 个候选。用户明确要求才用 iwork_cancel_task、iwork_retry_task。发信、派生子任务和提交成果由任务执行，原话中的这些要求请一并转交。分派后只报告分派结果，用用户的语言简短答复。";

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({"name":name,"description":description,"inputSchema":{
        "type":"object","properties":properties,"required":required,"additionalProperties":false
    }})
}
fn text() -> Value {
    json!({"type":"string","minLength":1})
}
fn title(n: usize) -> Value {
    json!({"type":"string","minLength":1,"maxLength":n})
}
fn files() -> Value {
    json!({"type":"array","items":text(),"description":"本工作区截图或文件的路径，每个不超过 20 MB"})
}
fn task() -> Value {
    json!({"title":title(MAX_TITLE),"goal":text(),"background":{"type":"string"},"reason":text(),
        "write_code":{"type":"boolean"},"project":text(),"vendor":text(),"model":text(),"effort":text(),
        "prerequisites":{"type":"array","items":text()}})
}
fn place() -> Value {
    json!({"title":title(MAX_TITLE),"goal":text(),"background":{"type":"string"},"reason":text(),
        "write_code":{"type":"boolean"},"project":text(),"vendor":text(),"parent":text(),"existing":text()})
}

pub fn catalog(dispatch: bool) -> Vec<Value> {
    if dispatch {
        return dispatch_tools();
    }
    let child = json!({"type":"object","properties":task(),"required":["title","goal","reason","write_code"],"additionalProperties":false});
    let option = json!({"type":"object","properties":{"name":text(),"effect":text(),"cost":text()},"required":["name","effect","cost"]});
    let topic = json!({"type":"object","properties":{"title":title(MAX_TITLE),"goal":text(),"background":{"type":"string"},"write_code":{"type":"boolean"}},"required":["title","goal","background","write_code"]});
    vec![
        tool(
            "iwork_send_letter",
            "给用户来信。choice 需 situation, options, recommendation(选项名称), rationale, impact。confirm 需 situation, question, impact。topics 需 description, topics。notice 需 text。不要发送过程进度。",
            json!({"kind":{"type":"string","enum":["choice","confirm","topics","notice"]},"title":title(MAX_SUBJECT),
                "situation":text(),"impact":text(),"question":text(),"recommendation":text(),"rationale":text(),
                "options":{"type":"array","minItems":2,"maxItems":5,"items":option},
                "description":text(),"topics":{"type":"array","minItems":2,"maxItems":MAX_BATCH,"items":topic},"text":text(),"files":files()}),
            &["kind", "title"],
        ),
        tool(
            "iwork_withdraw_letter",
            "撤回当前任务发出且待答复的信。",
            json!({"letter":text()}),
            &["letter"],
        ),
        tool(
            "iwork_spawn_tasks",
            "一次创建 1–50 个独立子任务。只传必要背景和派生理由，project 和 prerequisites 使用编号。",
            json!({"tasks":{"type":"array","minItems":1,"maxItems":MAX_BATCH,"items":child}}),
            &["tasks"],
        ),
        tool(
            "iwork_submit_result",
            "提交本任务成果。结论、可复现验证方法和遗留问题必填，无遗留请写「无」。截图和证据用 files 附上。",
            json!({"conclusion":text(),"verify":text(),"remaining":text(),"files":files()}),
            &["conclusion", "verify", "remaining"],
        ),
        tool(
            "iwork_get_task",
            "查看本任务与信件，或指定直接子任务编号查看其状态。不要轮询子任务，结束本轮后自动唤醒。",
            json!({"child":text()}),
            &[],
        ),
    ]
}

fn dispatch_tools() -> Vec<Value> {
    let mut creation = task();
    creation["message_id"] = text();
    creation["parent"] = text();
    let candidate = json!({"type":"object","properties":place(),"required":["title","project","goal","reason","write_code"],"additionalProperties":false});
    let control = json!({"task":text(),"message_id":text()});
    vec![
        tool(
            "iwork_list_projects",
            "列出可用项目的编号和名称。",
            json!({}),
            &[],
        ),
        tool(
            "iwork_search_tasks",
            "只查任务索引，可按项目编号、状态或关键词筛选。waiting_reply 包含每个有待答复信件的任务，active_pending 表示仍执行且有待答复信件，waiting_children 只等子任务。",
            json!({"project":text(),"status":{"type":"string","enum":["queued","active","validating","blocked","waiting_reply","active_pending","waiting_children","review_ready","failed","completed","cancelling","cancelled"]},"keyword":text()}),
            &[],
        ),
        tool(
            "iwork_create_task",
            "新建任务。填写触发消息编号、项目编号、标题、目标、是否写代码和归属理由，子任务加父编号 parent。",
            creation,
            &[
                "message_id",
                "project",
                "title",
                "goal",
                "reason",
                "write_code",
            ],
        ),
        tool(
            "iwork_append_to_task",
            "把触发消息的原话和附件送到现有任务。",
            json!({"task":text(),"message_id":text(),"reason":text(),"background":{"type":"string"}}),
            &["message_id", "task", "reason"],
        ),
        tool(
            "iwork_ask_placement",
            "有多种归属时提供候选，不要擅自创建。existing 为追加到任务，parent 为新建子任务，均省略表示根任务。",
            json!({"message_id":text(),"candidates":{"type":"array","minItems":2,"maxItems":3,"items":candidate}}),
            &["message_id", "candidates"],
        ),
        tool(
            "iwork_cancel_task",
            "仅在用户明确要求取消时使用。",
            control.clone(),
            &["message_id", "task"],
        ),
        tool(
            "iwork_retry_task",
            "仅在用户明确要求重试时使用。",
            control,
            &["message_id", "task"],
        ),
    ]
}

pub fn allowed(dispatch: bool, tool: &str) -> bool {
    catalog(dispatch).iter().any(|v| v["name"] == tool)
}
