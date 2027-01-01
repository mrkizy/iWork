//! 同一任务的命令串行执行，所有命令共享一个截止时间。停止会清理整个进程组。
use super::*;
use std::process::Stdio;
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, ChildStdin, Command};

mod transcript;
use transcript::Transcript;

pub(super) struct Report {
    evidence: Evidence,
    expected: String,
    failed: bool,
}

/// 先拦住检查进程，直到进程组外的观察者就绪。后台崩溃会让观察者收到 EOF。
/// 观察者使用独立进程组，避免它自己在清理其他成员之前被同一信号中断。
fn guarded_command(dir: &Path, cmd: &str) -> Result<(Child, Child, ChildStdin)> {
    let child = Command::new("/bin/sh")
        .args([
            "-c",
            r#"read -r go || exit 125; exec /bin/sh -c "$1" </dev/null"#,
            "iwork-run",
            cmd,
        ])
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
        .map_err(error)?;
    let pid = child
        .id()
        .ok_or_else(|| Fault::internal("检查进程已结束"))?;
    // 唯一的写端由调用方持有。主动结束时写入 done，任务异常丢弃时靠关闭管道清理。
    let mut guard = Command::new("/bin/sh")
        .args([
            "-c",
            r#"read -r done || kill -KILL "-$1""#,
            "iwork-watch",
            &pid.to_string(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(error)?;
    let life = guard.stdin.take().expect("存活管道");
    Ok((child, guard, life))
}

async fn commands(
    dir: &Path,
    list: &[String],
    stop: &CancellationToken,
    limit: Duration,
    files: &Files,
    output: &mut Transcript,
) -> Result<bool> {
    if list.is_empty() {
        output.note("未配置检查");
        return Ok(true);
    }
    let deadline = tokio::time::Instant::now() + limit;
    let expired = || Fault::unavailable("检查超过总时限，已停止");
    let cancelled = || Fault::new(Code::Cancelled, "已停止检查");
    let check_budget = || {
        if stop.is_cancelled() {
            return Err(cancelled());
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(expired());
        }
        Ok(())
    };
    for (i, cmd) in list.iter().enumerate() {
        check_budget()?;
        output.note(&format!("第 {} 项检查", i + 1));
        let (mut child, mut guard, mut life) = guarded_command(dir, cmd)?;
        let pid = child
            .id()
            .ok_or_else(|| Fault::internal("检查进程已结束"))?;
        let stdout = child.stdout.take().expect("管道");
        let stderr = child.stderr.take().expect("管道");
        let result = tokio::select! {
            biased;
            _ = stop.cancelled() => Err(cancelled()),
            _ = tokio::time::sleep_until(deadline) => Err(expired()),
            _ = guard.wait() => Err(Fault::internal("检查的存活管道意外关闭")),
            r = async {
                // 创建进程也可能耗完剩余时间。放行前最后一次核对，失败走相同的清理路径。
                check_budget()?;
                child.stdin.take().expect("启动管道").write_all(b"go\n").await.map_err(error)?;
                tokio::try_join!(
                    async { child.wait().await.map_err(error) },
                    output.capture(files, stdout, stderr),
                )
            } => r,
        };
        let (status, ()) = match result {
            Ok(r) => r,
            Err(fault) => {
                // SAFETY: 只向本次启动并以 pid 为组号的检查进程组发信号。
                let killed = unsafe { libc::kill(-(pid as i32), libc::SIGKILL) };
                if killed < 0 && std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
                {
                    return Err(error(std::io::Error::last_os_error()));
                }
                child.wait().await.map_err(error)?;
                drop(life);
                guard.wait().await.map_err(error)?;
                return Err(fault);
            }
        };
        life.write_all(b"done\n").await.map_err(error)?;
        if !guard.wait().await.map_err(error)?.success() {
            return Err(Fault::internal("检查进程组未正常退出"));
        }
        check_budget()?;
        output.note(&status.to_string());
        if !status.success() {
            return Ok(false);
        }
    }
    Ok(true)
}

async fn validate(
    spaces: TaskWorkspaces,
    files: Files,
    project: Project,
    t: Task,
    landing: bool,
    stop: CancellationToken,
) -> Result<Report> {
    let repo = PathBuf::from(&project.path);
    let logs = files.clone();
    let (t, mut report) = tokio::task::spawn_blocking(move || -> Result<_> {
        let expected = if landing {
            spaces.sync_target(&repo, &t)?
        } else {
            String::new()
        };
        let revision = spaces.checkpoint(&t)?;
        let (changes, patch) = spaces.changes(&t)?;
        let diff = if patch.is_empty() {
            None
        } else {
            Some(files.put("changes.diff", &patch)?)
        };
        Ok((
            t,
            Report {
                evidence: Evidence {
                    changes,
                    revision,
                    diff,
                    checks: String::new(),
                    check_log: None,
                },
                expected,
                failed: false,
            },
        ))
    })
    .await
    .map_err(error)??;
    if t.has_branch() {
        let mut transcript = Transcript::default();
        report.failed = !commands(
            Path::new(t.branch_dir()),
            &project.checks,
            &stop,
            Duration::from_secs(CHECK_SECONDS),
            &logs,
            &mut transcript,
        )
        .await?;
        (report.evidence.checks, report.evidence.check_log) = transcript.finish(&logs).await?;
    } else {
        report.evidence.checks = "非代码任务，无需代码检查".into();
    }
    Ok(report)
}

impl Writer {
    pub(super) fn reconcile_merges(&mut self) -> Result<()> {
        let pending: Vec<_> = self
            .board
            .tasks
            .values()
            .filter(|t| t.validation == Some(Validation::Integrating))
            .map(|t| t.id.clone())
            .collect();
        for id in pending {
            let task = &self.board.tasks[&id];
            let landing = task.merging;
            let project = self
                .board
                .projects
                .get(&task.project)
                .ok_or_else(|| Fault::missing("找不到中断合入的项目"))?;
            let repo = PathBuf::from(&project.path);
            let delivery = self
                .board
                .deliveries
                .get(&task.delivery)
                .ok_or_else(|| Fault::missing("找不到中断合入的交付记录"))?;
            let incorporated = self.spaces.incorporated(&repo, task, &delivery.revision);
            self.change(|e| e.reconcile_merge(&id, incorporated))?;
            self.clean_merged(&repo, &id, landing);
        }
        Ok(())
    }

    pub(super) fn check(&mut self, task: &str, landing: bool) -> Result<()> {
        let t = self.board.tasks[task].clone();
        let project = self
            .board
            .projects
            .get(&t.project)
            .ok_or_else(|| Fault::missing("找不到任务的项目"))?
            .clone();
        self.change(|e| e.begin_check(task))?;
        let cancel = CancellationToken::new();
        self.runs.insert(
            task.to_string(),
            Running {
                worker: id(),
                vendor: t.vendor.clone(),
                cancel: cancel.clone(),
                idle: None,
            },
        );
        let spaces = self.spaces.clone();
        let addr = self.addr.clone();
        let task = task.to_string();
        tokio::spawn(async move {
            let result = validate(spaces, addr.files.clone(), project, t, landing, cancel).await;
            if addr
                .post(Event::Checked {
                    task,
                    landing,
                    result,
                })
                .await
                .is_err()
            {
                tracing::warn!("check ended during shutdown")
            }
        });
        Ok(())
    }

    pub(super) fn checked(
        &mut self,
        task: &str,
        landing: bool,
        result: Result<Report>,
    ) -> Result<()> {
        let t = &self.board.tasks[task];
        if t.status == Status::Cancelling {
            return self.change(|e| e.stopped(task));
        }
        let project = &self.board.projects[&t.project];
        let repo = PathBuf::from(&project.path);
        // 退出非零的证据也必须随状态转换一次提交。不得先准备或尝试合入。
        if let Ok(Report {
            failed: true,
            evidence,
            ..
        }) = result
        {
            return self.change(|e| e.rejected_check(task, evidence));
        }
        let integrate = !independent(&self.board, t) && t.has_branch() && t.pending.is_empty();
        if (landing || integrate)
            && let Ok(report) = &result
        {
            self.change(|e| e.prepare_merge(task, report.evidence.clone()))?;
        }
        let t = &self.board.tasks[task];
        let result = result.and_then(|report| {
            if landing {
                self.spaces
                    .land(&repo, t, &report.expected, &report.evidence.revision)?;
            } else if integrate {
                let parent = &self.board.tasks[&t.parent];
                if parent.status == Status::Cancelling || parent.status.ended() {
                    return Err(Fault::conflict("上级任务已停止，保留分支"));
                }
                self.spaces
                    .integrate(parent, t, &report.evidence.revision)?;
            }
            Ok(report.evidence)
        });
        self.change(|e| {
            if landing {
                return e.landed(task, result);
            }
            match result {
                Ok(report) => e.passed(task, report),
                Err(f) => e.failed_check(task, &f.message),
            }
        })?;
        self.clean_merged(&repo, task, landing);
        Ok(())
    }

    fn clean_merged(&self, repo: &Path, task: &str, landing: bool) {
        let t = &self.board.tasks[task];
        if t.workspace.merged {
            let mut tasks = if landing {
                descendants(&self.board, task)
                    .into_iter()
                    .filter_map(|key| self.board.tasks.get(&key))
                    .filter(|child| child.workspace.merged && child.project == t.project)
                    .collect::<Vec<_>>()
            } else {
                vec![t]
            };
            tasks.sort_by_key(|v| std::cmp::Reverse(v.depth));
            for done in tasks {
                if let Err(f) = self.spaces.clean(repo, done, landing) {
                    self.diagnostic(&format!("已合入，清理未完成。{}", f.message));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    async fn commands(
        dir: &Path,
        list: &[String],
        stop: &CancellationToken,
        limit: Duration,
    ) -> Result<String> {
        let tmp = tempfile::tempdir().unwrap();
        let files = Files(tmp.path().into());
        let mut output = Transcript::default();
        let ok = super::commands(dir, list, stop, limit, &files, &mut output).await?;
        let (summary, log) = output.finish(&files).await?;
        assert!(log.is_none());
        if ok {
            Ok(summary)
        } else {
            Err(Fault::conflict(summary))
        }
    }
    #[tokio::test]
    async fn t7_t9_checks_fail_fast_and_have_one_deadline() {
        let dir = tempfile::tempdir().unwrap();
        let stop = CancellationToken::new();
        assert_eq!(
            commands(dir.path(), &[], &stop, Duration::ZERO)
                .await
                .unwrap(),
            "未配置检查"
        );
        let cmds = [
            "echo first".into(),
            "echo failed >&2; exit 4".into(),
            "touch not_run".into(),
        ];
        let err = commands(dir.path(), &cmds, &stop, Duration::from_secs(3))
            .await
            .unwrap_err();
        assert!(err.message.contains("first") && err.message.contains("failed"));
        assert!(!dir.path().join("not_run").exists());
        let cmds = ["sleep 0.12".into(), "sleep 0.12".into()];
        let err = commands(dir.path(), &cmds, &stop, Duration::from_millis(190))
            .await
            .unwrap_err();
        assert!(err.message.contains("时限"), "{}", err.message);
        stop.cancel();
        assert_eq!(
            commands(dir.path(), &cmds, &stop, Duration::from_secs(2))
                .await
                .unwrap_err()
                .code,
            Code::Cancelled
        );
    }

    #[tokio::test]
    async fn t7_t9_an_expired_deadline_never_starts_a_check() {
        let dir = tempfile::tempdir().unwrap();
        let stop = CancellationToken::new();
        let list = ["touch should_not_start".into()];
        // 先用不存在的工作区确定没有尝试启动，再核对真实目录中没有发生写入。
        for path in [dir.path().join("missing"), dir.path().to_owned()] {
            let fault = commands(&path, &list, &stop, Duration::ZERO)
                .await
                .unwrap_err();
            assert!(fault.message.contains("时限"), "{}", fault.message);
            assert!(!dir.path().join("should_not_start").exists());
        }
        stop.cancel();
        let fault = commands(dir.path(), &list, &stop, Duration::ZERO)
            .await
            .unwrap_err();
        assert_eq!(fault.code, Code::Cancelled);
    }

    #[tokio::test]
    async fn t7_ac10_losing_the_daemon_kills_the_check_group() {
        const MARKER: &str = "IWORK_TEST_LOSE_CHECK_PARENT";
        if let Some(root) = std::env::var_os(MARKER) {
            let command = "echo ready > started; i=0; while [ ! -f proceed ] && [ $i -lt 400 ]; do sleep 0.03; i=$((i+1)); done; if [ -f proceed ]; then touch duplicated; fi";
            commands(
                Path::new(&root),
                &[command.to_string()],
                &CancellationToken::new(),
                Duration::from_secs(30),
            )
            .await
            .unwrap();
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let mut host = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "ade::checks::tests::t7_ac10_losing_the_daemon_kills_the_check_group",
            ])
            .env(MARKER, dir)
            .stdout(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        tokio::time::timeout(Duration::from_secs(30), async {
            while !dir.join("started").exists() {
                assert!(host.try_wait().unwrap().is_none());
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        host.kill().await.unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
        std::fs::write(dir.join("proceed"), b"").unwrap();
        tokio::time::sleep(Duration::from_millis(750)).await;
        assert!(
            !dir.join("duplicated").exists(),
            "后台已经退出，检查命令仍在执行"
        );
    }
}

#[cfg(test)]
mod long_log_tests;
