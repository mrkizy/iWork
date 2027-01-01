//! 使用真实的事件写入、投影与调度路径。衡量组件开销，不代替图形或厂商会话实测。
//! IWORK_BENCH_FIXTURE 指向尚不存在的目录时保留一次新建的、全是等待状态的压力测试库。
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use iwork_core::ade::{Edit, Work, next_work};
use iwork_domain::ade::{Answer, Board, Message, Project, Record, Status, Task, Wait};
use iwork_ports::ade::{Commit, Journal};
use iwork_store::{DataDir, ade::TaskStore};
use serde_json::json;

const SIZE: usize = 500;
const WIDTH: usize = 7;
const ROOT: &str = "task-000";
const PAGE: usize = 100;

fn new_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!("work-{:05}", NEXT.fetch_add(1, Ordering::Relaxed))
}

fn workload(dir: &Path, store: &mut TaskStore, vendor: &str) -> Board {
    let previous = store.load().unwrap();
    let mut b = previous.clone();
    let project = Project {
        id: "reports".into(),
        name: "季度报告".into(),
        path: dir.to_str().unwrap().to_string(),
        ..Default::default()
    };
    b.projects.insert(project.id.clone(), project);
    for i in 0..SIZE {
        let id = format!("task-{i:03}");
        let (parent, depth) = if i == 0 {
            (String::new(), 1)
        } else {
            let p = format!("task-{:03}", (i - 1) / WIDTH);
            let depth = 1 + b.tasks[&p].depth;
            (p, depth)
        };
        let leaf = i * WIDTH + 1 >= SIZE;
        b.tasks.insert(
            id.clone(),
            Task {
                id: id.clone(),
                project: "reports".into(),
                root: ROOT.into(),
                parent,
                depth,
                vendor: vendor.into(),
                created: 1,
                title: format!("核实报告第 {i} 节"),
                goal: "核实来源，列出需要修订的数据和对应页码".into(),
                reason: "核对汇总数据".into(),
                status: if leaf {
                    Status::Active
                } else {
                    Status::Blocked
                },
                wait: (!leaf).then_some(Wait::Children),
                ..Default::default()
            },
        );
        if leaf {
            Edit::new(&mut b, 1, new_id)
                .confirm(
                    &id,
                    &format!("第 {i} 节是否按季度汇总"),
                    "来源有季度和年度两种。",
                    "使用季度数据吗？",
                    "agent",
                )
                .unwrap();
        }
    }
    save(store, &previous, &b, &[]);
    assert_eq!(store.load().unwrap(), b);
    b
}

fn save(store: &mut TaskStore, prev: &Board, next: &Board, records: &[Record]) {
    let receipt = store
        .commit(Commit {
            key: &new_id(),
            actor: "test",
            at: 2,
            answer: &json!({}),
            previous: prev,
            current: next,
            records,
        })
        .unwrap();
    assert!(!receipt.replayed);
    assert!(receipt.last >= receipt.first);
}

fn report(name: &str, parallel: u8, mut samples: Vec<u64>) {
    samples.sort_unstable();
    let pct = |n: usize| samples[(samples.len() * n).div_ceil(100) - 1];
    println!(
        "{}",
        json!({"metric":name,"parallel":parallel,"unit":"us","samples":samples.len(),
        "p50":pct(50),"p95":pct(95),"p99":pct(99),"max":samples.last()})
    );
}

fn micros(start: Instant) -> u64 {
    start.elapsed().as_micros().try_into().unwrap()
}

fn history(store: &mut TaskStore, board: &Board, total: usize) {
    let start = Instant::now();
    for offset in (0..total).step_by(500) {
        let chunk = (offset..total.min(offset + 500))
            .map(|i| Record {
                task: ROOT.into(),
                message: Message {
                    id: format!("msg-{i}"),
                    role: "agent".into(),
                    at: i as i64,
                    text: format!(
                        "第 {i} 行历史数据。核对原始文件中的页码、币种和汇总口径，记录差异。"
                    ),
                    files: vec![],
                },
            })
            .collect::<Vec<_>>();
        save(store, board, board, &chunk);
    }
    println!(
        "{}",
        json!({"metric":"write_history","messages":total,"ms":start.elapsed().as_millis()})
    );
    let mut samples = Vec::new();
    let mut count = total;
    let mut before = 0;
    loop {
        let start = Instant::now();
        let page = store.history(ROOT, before, PAGE).unwrap();
        samples.push(micros(start));
        if page.is_empty() {
            break;
        }
        before = page[0].0;
        for (_, r) in page.iter().rev() {
            count -= 1;
            assert_eq!(r.message.id, format!("msg-{count}"));
        }
    }
    assert_eq!(count, 0);
    report("history_page", 0, samples);
}

fn wake(board: &Board, parallel: u8, rounds: usize) {
    let mut samples = Vec::new();
    for _ in 0..rounds {
        let start = Instant::now();
        let mut b = board.clone();
        b.settings.parallel = parallel;
        let outstanding: Vec<_> = b
            .letters
            .keys()
            .take(usize::from(parallel) + 1)
            .cloned()
            .collect();
        let mut edit = Edit::new(&mut b, 3, new_id);
        for letter in outstanding {
            edit.reply(
                &letter,
                Answer {
                    action: "yes".into(),
                    ..Default::default()
                },
            )
            .unwrap();
        }
        let mut running = BTreeSet::new();
        while let Some(action) = next_work(edit.board, &running) {
            let Work::Run(id) = action else {
                panic!("调度结果错误")
            };
            edit.start(&id).unwrap();
            assert!(running.insert(id));
        }
        assert_eq!(running.len(), usize::from(parallel));
        samples.push(micros(start));
    }
    report("reply_to_slots", parallel, samples);
}

fn setting(name: &str, default: usize) -> usize {
    let n = std::env::var(name).map_or(default, |v| v.parse().unwrap());
    assert!(n > 0);
    n
}

fn main() {
    if !std::env::args().any(|a| a == "--bench") {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let root = std::env::var_os("IWORK_BENCH_FIXTURE")
        .map_or_else(|| temp.path().join("data"), Into::into);
    std::fs::create_dir(&root).expect("基准只接受全新目录");
    let dir = DataDir::from_root(root.clone());
    let vendor = std::env::var("IWORK_BENCH_VENDOR").unwrap_or_else(|_| "codex".into());
    assert!(
        matches!(vendor.as_str(), "codex" | "claude"),
        "未知的基准厂商"
    );
    let mut store = TaskStore::open(&dir, 0, &vendor).unwrap();
    let board = workload(&root, &mut store, &vendor);
    assert_eq!(board.settings.vendor, vendor);
    assert_eq!(board.tasks.len(), SIZE);
    assert!(
        board
            .tasks
            .values()
            .all(|t| t.vendor == vendor && t.status == Status::Blocked)
    );
    let total = setting("IWORK_BENCH_MESSAGES", 100_000);
    let rounds = setting("IWORK_BENCH_ROUNDS", 100);
    history(&mut store, &board, total);
    for parallel in [4, 16] {
        wake(&board, parallel, rounds);
    }
    drop(store);
    let start = Instant::now();
    let reopened = TaskStore::open(&dir, 3, &vendor).unwrap();
    let actual = reopened.load().unwrap();
    let page = reopened.history(ROOT, 0, PAGE).unwrap();
    let elapsed = micros(start);
    assert_eq!(actual, board);
    assert_eq!(page.len(), PAGE.min(total));
    println!(
        "{}",
        json!({"metric":"reopen_load_first_page","messages":total,"nodes":SIZE,"us":elapsed})
    );
}
