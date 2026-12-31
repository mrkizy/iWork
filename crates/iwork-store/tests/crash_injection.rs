//! 卡验收 1 / 方案 S1：子进程循环提交命令，父进程在随机时刻 kill（Unix SIGKILL / Windows
//! TerminateProcess），重复 ≥ 200 次。每次重启后断言：所有已返回「已提交」的命令都在、没有半个事务、
//! `seq` 连续无洞、`integrity_check` 为 ok、投影与事件重放的结果一致。
//!
//! 子进程就是本测试二进制自己：带环境变量 `IWORK_STORE_CRASH_CHILD=<数据目录>` 只跑
//! `crash_child`，它一直提交直到被杀，每拿到一个 `Ok` 就往 stdout 写一行 `ACK <id> <first> <last>`。
//! 库建在系统临时目录，测试结束自动删除。

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use iwork_domain::ade::{Board, Message, Record, Task};
use iwork_ports::ade::{Commit, Journal};
use iwork_proto::pb::domain_event::Event;
use iwork_store::{DataDir, ade::TaskStore};
use serde_json::json;

struct Env {
    dir: DataDir,
    _temp: tempfile::TempDir,
}
impl Env {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        Self {
            dir: DataDir::from_root(temp.path().to_owned()),
            _temp: temp,
        }
    }
    fn open(&self) -> TaskStore {
        TaskStore::open(&self.dir, 0, "v").unwrap()
    }
}

const CHILD_ENV: &str = "IWORK_STORE_CRASH_CHILD";
const ROUND_ENV: &str = "IWORK_STORE_CRASH_ROUND";
const ROUNDS: u64 = 200;
/// 每隔几轮（及最后一轮）做一次重建逐表比对：它随库变大线性变慢，每轮都做会让测试变成平方级
const FULL_CHECK_EVERY: u64 = 25;
const WRITERS: u64 = 4;

/// 第 `round` 轮第 `writer` 个线程的第 `k` 条命令：编号全局唯一，事件里的实体 ID 也唯一。
fn command_number(round: u64, writer: u64, k: u64) -> u128 {
    u128::from(round) * 10_000_000 + u128::from(writer) * 1_000_000 + u128::from(k) + 1
}

fn cmd_id(n: u128) -> String {
    format!("ade-kill-{n}")
}

// 每次生成一条任务事件、一条输入记录和一条 outbox。工作线程并发提交互不相交的行。
fn submit(store: &mut TaskStore, n: u128) -> (u64, u64) {
    let mut next = Board::default();
    let key = cmd_id(n);
    let msg = Message {
        id: key.clone(),
        role: "user".into(),
        text: format!("question {n}"),
        at: 1,
        ..Default::default()
    };
    let task = Task {
        id: key.clone(),
        root: key.clone(),
        title: format!("test {n}"),
        goal: msg.text.clone(),
        depth: 1,
        pending: vec![msg.clone()],
        ..Default::default()
    };
    next.tasks.insert(key.clone(), task);
    let r = store
        .commit(Commit {
            key: &key,
            actor: "user",
            at: 1,
            answer: &json!({"id":key}),
            previous: &Board::default(),
            current: &next,
            records: &[Record {
                task: key.clone(),
                message: msg,
            }],
        })
        .unwrap();
    assert!(!r.replayed);
    (r.first, r.last)
}

/// 子进程怎么跑：正常是一直提交直到被杀；另外两种只给对照测试用，模拟「子进程没进提交循环就退了」。
const MODE_ENV: &str = "IWORK_STORE_CRASH_MODE";
const MODE_EXIT_BEFORE_READY: &str = "exit_before_ready";
const MODE_EXIT_AFTER_READY: &str = "exit_after_ready";
/// 子进程 stdout 到 EOF 之后，最多等它退出这么久。
const EXIT_AFTER_EOF_LIMIT: Duration = Duration::from_secs(60);

/// 子进程入口。没有环境变量时什么都不做（正常跑测试时它是个空测试）。
/// 打开存储后先写一行 `READY <轮次>` 握手，再进提交循环。
#[test]
fn crash_child() {
    let Some(root) = std::env::var_os(CHILD_ENV) else {
        return;
    };
    let round: u64 = std::env::var(ROUND_ENV).unwrap().parse().unwrap();
    let mode = std::env::var(MODE_ENV).unwrap_or_default();
    if mode == MODE_EXIT_BEFORE_READY {
        return;
    }
    let dir = DataDir::from_root(PathBuf::from(root));
    let store = Arc::new(std::sync::Mutex::new(
        TaskStore::open(&dir, 0, "v").unwrap(),
    ));
    let out = Arc::new(std::sync::Mutex::new(std::io::stdout()));
    {
        let mut out = out.lock().unwrap();
        writeln!(out, "READY {round}").unwrap();
        out.flush().unwrap();
    }
    if mode == MODE_EXIT_AFTER_READY {
        return;
    }
    let handles: Vec<_> = (0..WRITERS)
        .map(|w| {
            let (store, out) = (store.clone(), out.clone());
            std::thread::spawn(move || {
                // 一直提交，直到被父进程杀掉
                for k in 0..u64::MAX {
                    let n = command_number(round, w, k);
                    let (first, last) = submit(&mut store.lock().unwrap(), n);
                    let mut out = out.lock().unwrap();
                    writeln!(out, "ACK {n} {first} {last}").unwrap();
                    out.flush().unwrap();
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
}

/// 不引随机数 crate：xorshift，种子取当前时间，失败时打印出来便于复现。
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

type Acks = Vec<(u128, (u64, u64))>;

/// 跑一轮：起子进程 → 等 `READY` 握手 → 再等 `delay` → 确认子进程还在跑 → kill → 收 ACK。
/// 子进程没握手就退出、或被杀之前已经自己退出，都返回带退出状态与 stderr 的错误：
/// 这样的一轮没有在提交中途被杀，不能算数。
fn run_round(
    exe: &Path,
    root: &Path,
    round: u64,
    delay: Duration,
    mode: &str,
) -> Result<Acks, String> {
    let mut child = Command::new(exe)
        .args(["--exact", "crash_child", "--nocapture", "--test-threads=1"])
        .env(CHILD_ENV, root)
        .env(ROUND_ENV, round.to_string())
        .env(MODE_ENV, mode)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("起子进程失败：{e}"))?;
    let (line_tx, line_rx) = std::sync::mpsc::channel::<String>();
    let stdout = child.stdout.take().unwrap();
    let out_reader = std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if line_tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut stderr = child.stderr.take().unwrap();
    let err_reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = std::io::Read::read_to_string(&mut stderr, &mut s);
        s
    });
    let early_exit = |child: &mut std::process::Child, what: &str| -> Option<String> {
        let status = child.try_wait().ok().flatten()?;
        Some(format!("第 {round} 轮子进程{what}就退出了（{status}）"))
    };
    // 握手
    let mut acks: Acks = Vec::new();
    let handshake_deadline = Instant::now() + Duration::from_secs(30);
    let mut ready = false;
    while !ready {
        match line_rx.recv_timeout(Duration::from_millis(20)) {
            // libtest 先打印 `test crash_child ... ` 不换行，握手串跟在它后面
            Ok(line) => ready = line.ends_with(&format!("READY {round}")),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if !ready && Instant::now() > handshake_deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "第 {round} 轮子进程 30 秒内没有握手；stderr：{}",
                err_reader.join().unwrap_or_default()
            ));
        }
    }
    if !ready {
        // stdout 已到 EOF：子进程正在退出，等它收尸拿退出状态。EOF 到被系统回收之间在慢机器上可能要好几秒，
        // 所以上限给得很宽；到点还没退就是真卡住了（关了 stdout 却不退），杀掉报错，不让整套测试一直挂着。
        // 用 try_wait 轮询而不是把 wait 放进别的线程：std 里 wait 阻塞时没法从外面杀它（本 crate 不依赖 libc）
        let exit_deadline = Instant::now() + EXIT_AFTER_EOF_LIMIT;
        let msg = loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    break format!("第 {round} 轮子进程在握手前就退出了（{status}）");
                }
                Ok(None) if Instant::now() < exit_deadline => {
                    std::thread::sleep(Duration::from_millis(10))
                }
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break format!(
                        "第 {round} 轮子进程关了 stdout 却 {EXIT_AFTER_EOF_LIMIT:?} 内一直没退（已杀掉）"
                    );
                }
                Err(e) => return Err(format!("try_wait 失败：{e}")),
            }
        };
        let _ = out_reader.join();
        return Err(format!(
            "{msg}；stderr：{}",
            err_reader.join().unwrap_or_default()
        ));
    }
    std::thread::sleep(delay);
    if let Some(msg) = early_exit(&mut child, "在被杀之前") {
        let _ = out_reader.join();
        return Err(format!(
            "{msg}；stderr：{}",
            err_reader.join().unwrap_or_default()
        ));
    }
    child.kill().map_err(|e| format!("kill 失败：{e}"))?; // Unix 上是 SIGKILL
    let status = child.wait().map_err(|e| format!("wait 失败：{e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if status.signal() != Some(9) {
            return Err(format!(
                "第 {round} 轮子进程不是被 SIGKILL 结束的（{status}）"
            ));
        }
    }
    #[cfg(not(unix))]
    let _ = status;
    out_reader
        .join()
        .map_err(|_| "读 stdout 的线程 panic".to_owned())?;
    // 读到的 ACK 一定是子进程在 COMMIT 返回之后才写的；被杀时写了一半的行被 parse 丢掉
    acks.extend(line_rx.try_iter().filter_map(|l| {
        let mut it = l.strip_prefix("ACK ")?.split(' ');
        let n: u128 = it.next()?.parse().ok()?;
        let first: u64 = it.next()?.parse().ok()?;
        let last: u64 = it.next()?.parse().ok()?;
        Some((n, (first, last)))
    }));
    drop(err_reader);
    Ok(acks)
}

#[test]
fn kill_during_commits_never_loses_acknowledged_commands() {
    if std::env::var_os(CHILD_ENV).is_some() {
        return;
    }
    let exe = std::env::current_exe().unwrap();
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos() as u64
        | 1;
    let mut rng = Rng(seed);
    eprintln!("crash_injection 种子 {seed}");
    let env = Env::new();
    let mut acked: BTreeMap<u128, (u64, u64)> = BTreeMap::new();
    let started = Instant::now();

    for round in 0..ROUNDS {
        let delay = Duration::from_millis(10 + rng.next() % 191);
        let acks = run_round(&exe, env.dir.root(), round, delay, "")
            .unwrap_or_else(|e| panic!("种子 {seed}：{e}"));
        acked.extend(acks);

        let t = Instant::now();
        let full = round % FULL_CHECK_EVERY == 0 || round + 1 == ROUNDS;
        let head = verify(&env, &acked, full);
        eprintln!(
            "第 {round} 轮：MAX(seq) = {head}，累计已确认 {} 条，校验 {:?}",
            acked.len(),
            t.elapsed()
        );
    }
    assert!(
        acked.len() as u64 >= ROUNDS,
        "对照：确实有命令被确认（{}）",
        acked.len()
    );
    eprintln!("crash_injection：{ROUNDS} 轮，用时 {:?}", started.elapsed());
}

/// 对照（第 1 轮审查 1/F-7）：子进程没进提交循环就退出的一轮，`run_round` 必须报错，
/// 不能当成一次有效的提交中途崩溃。
#[test]
fn child_that_exits_early_is_not_counted_as_a_round() {
    if std::env::var_os(CHILD_ENV).is_some() {
        return;
    }
    let exe = std::env::current_exe().unwrap();
    let env = Env::new();
    for mode in [MODE_EXIT_BEFORE_READY, MODE_EXIT_AFTER_READY] {
        let r = run_round(&exe, env.dir.root(), 0, Duration::from_millis(300), mode);
        let err = r.expect_err(mode);
        assert!(err.contains("退出"), "{mode}：{err}");
    }
    // 正常模式能跑通一轮（对照：判定不是一律失败）
    run_round(&exe, env.dir.root(), 1, Duration::from_millis(50), "").expect("正常一轮");
}

/// 重启后的断言；`full` 时再加重建逐表比对。返回 `MAX(seq)`。
fn verify(env: &Env, acked: &BTreeMap<u128, (u64, u64)>, full: bool) -> i64 {
    let db = env.dir.db_path();
    // 重启：打开存储（走协议门、迁移、next_seq 的启动路径）
    let store = env.open();
    let conn = rusqlite::Connection::open(&db).unwrap();
    let ok: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap();
    assert_eq!(ok, "ok");

    // seq 从 1 连续到 MAX
    let (count, max): (i64, i64) = conn
        .query_row(
            "SELECT COUNT(*), COALESCE(MAX(seq), 0) FROM events",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(count, max, "seq 有洞");
    let min: i64 = conn
        .query_row("SELECT COALESCE(MIN(seq), 1) FROM events", [], |r| r.get(0))
        .unwrap();
    assert_eq!(min, 1);

    // 已确认的命令都在，序号与回执一致
    let mut stmt = conn
        .prepare("SELECT first_seq, last_seq FROM commands WHERE command_id = ?1")
        .unwrap();
    for (n, (first, last)) in acked {
        let row: (i64, i64) = stmt
            .query_row([cmd_id(*n)], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap_or_else(|e| panic!("已确认的命令 {n} 不见了：{e}"));
        assert_eq!(row, (*first as i64, *last as i64), "命令 {n}");
    }

    // 没有半个事务：每条记下的命令，事件数、outbox 条数都完整；没有不属于任何命令的事件
    let broken: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM commands c
             LEFT JOIN events e ON e.seq = c.first_seq
             LEFT JOIN events f ON f.seq = c.last_seq
             LEFT JOIN ade_results a ON a.command_id=c.command_id
             LEFT JOIN ade_outbox o ON c.command_id=o.id
             LEFT JOIN ade_records r ON c.last_seq=r.seq
             LEFT JOIN ade_tasks t ON c.command_id=t.id
             WHERE c.command_id LIKE 'ade-kill-%' AND (
                e.command_id IS NOT c.command_id OR f.command_id IS NOT c.command_id OR
                c.last_seq <> c.first_seq+1 OR o.task IS NOT c.command_id
                OR r.task IS NOT c.command_id OR t.seq IS NOT c.first_seq
                OR a.command_id IS NULL OR o.delivery IS NOT 'queued')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(broken, 0, "有命令只写了一半");
    let orphan: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM events e WHERE NOT EXISTS \
             (SELECT 1 FROM commands c WHERE c.command_id = e.command_id)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(orphan, 0, "有事件不属于任何已提交的命令");

    let totals: (i64, i64, i64, i64, i64) = conn
        .query_row(
            "SELECT (SELECT COUNT(*) FROM ade_tasks), (SELECT COUNT(*) FROM ade_records),
       (SELECT COUNT(*) FROM ade_outbox), (SELECT COUNT(*) FROM ade_results),
       (SELECT COUNT(*) FROM commands)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap();
    let num = (max - 1) / 2;
    assert_eq!(max, 1 + 2 * num);
    assert_eq!(totals, (num, num, num, num + 1, num + 1));
    if full {
        // 独立重放全部事件，比对每一条任务行、执行记录、投递正文和幂等返回值。
        let mut rebuilt = Board::default();
        let mut cursor = 0;
        let mut records = 0;
        while cursor < max as u64 {
            let page = store.replay(cursor, max as u64, 512).unwrap();
            assert!(!page.is_empty());
            for ev in page {
                assert_eq!(ev.seq, cursor + 1);
                cursor = ev.seq;
                let Some(Event::AdeChanged(p)) = ev.event.unwrap().event else {
                    panic!("未知事件")
                };
                match p.collection.as_str() {
                    "settings" => rebuilt.settings = serde_json::from_slice(&p.value_json).unwrap(),
                    "tasks" => {
                        rebuilt
                            .tasks
                            .insert(p.id, serde_json::from_slice(&p.value_json).unwrap());
                    }
                    "records" => {
                        records += 1;
                        let rec: Record = serde_json::from_slice(&p.value_json).unwrap();
                        assert_eq!(
                            rebuilt.tasks[&p.id].pending.as_slice(),
                            std::slice::from_ref(&rec.message)
                        );
                        let data: Vec<u8> = conn
                            .query_row("SELECT data FROM ade_outbox WHERE id=?1", [&p.id], |r| {
                                r.get(0)
                            })
                            .unwrap();
                        assert_eq!(
                            serde_json::from_slice::<Message>(&data).unwrap(),
                            rec.message
                        );
                        assert_eq!(store.history(&p.id, 0, 2).unwrap(), [(cursor, rec)]);
                        let saved = store.receipt(&p.id).unwrap().unwrap();
                        assert!(saved.replayed);
                        assert_eq!(saved.answer, json!({"id":p.id}));
                    }
                    _ => panic!("意外的投影"),
                }
            }
        }
        assert_eq!(records, num);
        assert_eq!(rebuilt, store.load().unwrap());
    }
    max
}
