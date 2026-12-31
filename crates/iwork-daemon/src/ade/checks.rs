//! 同一任务的命令串行执行，所有命令共享一个截止时间。停止会清理整个进程组。
use super::*;
use std::process::Stdio;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

const OUTPUT: usize = 32 * 1024;
pub(super) struct Report {
    evidence: Evidence,
    expected: String,
}

async fn read_tail(mut stream: impl AsyncRead + Unpin) -> Result<String> {
    let mut buf = [0; 8192];
    let mut out = Vec::new();
    let mut cut = false;
    loop {
        let n = stream.read(&mut buf).await.map_err(error)?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        if out.len() > OUTPUT {
            out.drain(..out.len() - OUTPUT);
            cut = true;
        }
    }
    let prefix = if cut {
        "…（仅保留末尾输出）\n"
    } else {
        ""
    };
    Ok(format!("{prefix}{}", String::from_utf8_lossy(&out)))
}

async fn commands(
    dir: &Path,
    list: &[String],
    stop: &CancellationToken,
    limit: Duration,
) -> Result<String> {
    if list.is_empty() {
        return Ok("未配置检查".into());
    }
    let mut output = String::new();
    let deadline = tokio::time::Instant::now() + limit;
    for cmd in list {
        if stop.is_cancelled() {
            return Err(Fault::new(Code::Cancelled, "已停止检查"));
        }
        let mut child = Command::new("/bin/sh")
            .arg("-c")
            .arg(cmd)
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .kill_on_drop(true)
            .spawn()
            .map_err(error)?;
        let pid = child
            .id()
            .ok_or_else(|| Fault::internal("检查进程已结束"))?;
        let stdout = child.stdout.take().expect("管道");
        let stderr = child.stderr.take().expect("管道");
        let result = tokio::select! {
            r=async{tokio::join!(child.wait(),read_tail(stdout),read_tail(stderr))}=>Ok(r),
            _=stop.cancelled()=>Err(Fault::new(Code::Cancelled,"已停止检查")),
            _=tokio::time::sleep_until(deadline)=>Err(Fault::unavailable("检查超过总时限，已停止")),
        };
        let (status, out, err) = match result {
            Ok(r) => r,
            Err(fault) => {
                // SAFETY: 只向本次启动并以 pid 为组号的检查进程组发信号。
                let killed = unsafe { libc::kill(-(pid as i32), libc::SIGKILL) };
                if killed < 0 && std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
                {
                    return Err(error(std::io::Error::last_os_error()));
                }
                child.wait().await.map_err(error)?;
                return Err(fault);
            }
        };
        let status = status.map_err(error)?;
        output.push_str(&format!("$ {cmd}\n{}{}\n{status}\n", out?, err?));
        if output.len() > OUTPUT * 3 {
            let start = output.ceil_char_boundary(output.len() - OUTPUT * 2);
            output = format!("…（较早输出已截断）\n{}", &output[start..]);
        }
        if !status.success() {
            return Err(Fault::conflict(output));
        }
    }
    Ok(output)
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
                },
                expected,
            },
        ))
    })
    .await
    .map_err(error)??;
    report.evidence.checks = if t.has_branch() {
        commands(
            Path::new(t.branch_dir()),
            &project.checks,
            &stop,
            Duration::from_secs(CHECK_SECONDS),
        )
        .await?
    } else {
        "非代码任务，无需代码检查".into()
    };
    Ok(report)
}

impl Writer {
    pub(super) fn check(&mut self, task: &str, landing: bool) -> Result<()> {
        let t = self.board.tasks[task].clone();
        let project = self
            .board
            .projects
            .get(&t.project)
            .ok_or_else(|| Fault::missing("找不到任务的项目"))?
            .clone();
        let cancel = CancellationToken::new();
        self.runs.insert(
            task.to_string(),
            Running {
                attempt: id(),
                vendor: t.vendor.clone(),
                cancel: cancel.clone(),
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
        let result = result.and_then(|report| {
            if landing {
                self.spaces
                    .land(&repo, t, &report.expected, &report.evidence.revision)?;
            } else if !independent(&self.board, t) && t.has_branch() && t.pending.is_empty() {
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
                if let Err(f) = self.spaces.clean(&repo, done, landing) {
                    self.diagnostic(&format!("已合入，清理未完成。{}", f.message));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert!(err.message.contains("时限"));
        stop.cancel();
        assert_eq!(
            commands(dir.path(), &cmds, &stop, Duration::from_secs(2))
                .await
                .unwrap_err()
                .code,
            Code::Cancelled
        );
    }
}
