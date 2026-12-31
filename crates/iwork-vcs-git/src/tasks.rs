//! 每个任务持有单独的检出。目标分支只在用户明确选择合入后更新。
use iwork_domain::ade::{Fault, Result, Task, Workspace};
use iwork_ports::ade::Workspaces;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

#[derive(Debug, Clone)]
pub struct TaskWorkspaces(pub PathBuf);

fn run(dir: &Path, args: &[&str]) -> Result<Output> {
    Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Fault::unavailable(format!("启动 git {} 失败，{e}", args[0])))
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let output = run(dir, args)?;
    if !output.status.success() {
        return Err(Fault::conflict(format!(
            "git {} 失败，{}",
            args[0],
            String::from_utf8_lossy(&output.stderr)
                .trim()
                .chars()
                .take(2048)
                .collect::<String>()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim_end().into())
}
fn branch(dir: &Path) -> Result<String> {
    git(dir, &["symbolic-ref", "-q", "--short", "HEAD"])
}
fn revision(dir: &Path, r: &str) -> Result<String> {
    git(
        dir,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{r}^{{commit}}"),
        ],
    )
}
fn dirty(dir: &Path) -> Result<bool> {
    Ok(!git(
        dir,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )?
    .is_empty())
}
fn path(p: &Path) -> Result<&str> {
    p.to_str()
        .ok_or_else(|| Fault::invalid("路径含有非 UTF-8 字符"))
}
fn prepare_dir(p: &Path) -> Result<()> {
    fs::create_dir_all(p)
        .map_err(|e| Fault::internal(format!("创建目录 {} 失败，{e}", p.display())))
}

fn checkout(t: &Task) -> Result<&Path> {
    let path = Path::new(t.branch_dir());
    if !path.is_absolute() || branch(path)? != format!("iwork/{}", t.id) {
        return Err(Fault::conflict(format!(
            "任务 {} 的工作区已切换分支，未自动提交",
            t.title
        )));
    }
    Ok(path)
}

fn verified<'a>(t: &'a Task, checked: &str) -> Result<&'a Path> {
    let dir = checkout(t)?;
    if revision(dir, "HEAD")? != checked || dirty(dir)? {
        return Err(Fault::conflict(
            "检查期间任务分支或工作区发生变化，请重新检查后合入",
        ));
    }
    Ok(dir)
}

fn ancestor(dir: &Path, a: &str, b: &str) -> Result<bool> {
    let out = run(dir, &["merge-base", "--is-ancestor", a, b])?;
    match out.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(Fault::conflict("无法核对分支关系")),
    }
}

fn merge(dir: &Path, head: &str) -> Result<()> {
    if ancestor(dir, head, "HEAD")? {
        return Ok(());
    }
    if dirty(dir)? {
        return Err(Fault::conflict("合入工作区存在未提交改动，未修改分支"));
    }
    let before = revision(dir, "HEAD")?;
    let out = run(
        dir,
        &["merge", "--no-ff", "--no-edit", "--no-autostash", head],
    )?;
    if out.status.success() {
        return Ok(());
    }
    let conflicts = git(dir, &["diff", "--name-only", "--diff-filter=U", "-z"])?;
    if run(dir, &["rev-parse", "--verify", "MERGE_HEAD"])?
        .status
        .success()
    {
        git(dir, &["merge", "--abort"])?;
    }
    if revision(dir, "HEAD")? != before || dirty(dir)? {
        return Err(Fault::internal("合并中断后检出状态变化，请检查工作区"));
    }
    if !conflicts.is_empty() {
        return Err(Fault::conflict(format!(
            "合并冲突，已恢复原分支。冲突文件\n{}",
            conflicts.trim_end_matches('\0').replace('\0', "\n")
        )));
    }
    Err(Fault::conflict(format!(
        "合并失败，{}",
        String::from_utf8_lossy(&out.stderr).trim()
    )))
}

fn checked_out(repo: &Path, target: &str) -> Result<Option<PathBuf>> {
    let list = git(repo, &["worktree", "list", "--porcelain", "-z"])?;
    let mut dir = None;
    let needle = format!("branch refs/heads/{target}");
    for entry in list.split('\0') {
        if let Some(path) = entry.strip_prefix("worktree ") {
            dir = Some(PathBuf::from(path))
        } else if entry == needle {
            return Ok(dir);
        }
    }
    Ok(None)
}

fn clean_target(repo: &Path, task: &Task) -> Result<Option<PathBuf>> {
    let dir = checked_out(repo, &task.workspace.target)?;
    if let Some(path) = &dir
        && dirty(path)?
    {
        return Err(Fault::conflict(
            "目标分支工作副本有未提交的改动，请先处理后再合入",
        ));
    }
    Ok(dir)
}

impl TaskWorkspaces {
    fn create_branch(&self, repo: &Path, t: &Task, parent: Option<&Task>) -> Result<Workspace> {
        let dir = self.0.join("worktrees").join(&t.project).join(&t.id);
        let name = format!("iwork/{}", t.id);
        let mut w = t.workspace.clone();
        if w.base.is_empty() {
            if let Some(p) = parent.filter(|p| p.project == t.project) {
                if p.workspace.branch.is_empty() {
                    return Err(Fault::conflict("上级任务的分支尚未就绪"));
                }
                w.base = revision(repo, &format!("refs/heads/{}", p.workspace.branch))?;
                w.target = p.workspace.branch.clone();
            } else {
                w = self.capture(repo)?
            }
        }
        if dir.exists() {
            if branch(&dir)? != name {
                return Err(Fault::conflict("已存在的工作区与任务不匹配"));
            }
        } else {
            prepare_dir(dir.parent().expect("工作区总有上级目录"))?;
            let exists = run(
                repo,
                &[
                    "show-ref",
                    "--verify",
                    "--quiet",
                    &format!("refs/heads/{name}"),
                ],
            )?;
            if exists.status.success() {
                if !ancestor(repo, &w.base, &name)? {
                    return Err(Fault::conflict("已有分支的起点与任务不符"));
                }
                git(repo, &["worktree", "add", "--", path(&dir)?, &name])?;
            } else {
                git(
                    repo,
                    &["worktree", "add", "-b", &name, "--", path(&dir)?, &w.base],
                )?;
            }
        }
        w.path = path(&dir)?.to_owned();
        w.branch = name;
        Ok(w)
    }
}

impl Workspaces for TaskWorkspaces {
    fn capture(&self, repo: &Path) -> Result<Workspace> {
        let target = match branch(repo) {
            Ok(name) => name,
            Err(_) => {
                let remote = run(
                    repo,
                    &["symbolic-ref", "-q", "--short", "refs/remotes/origin/HEAD"],
                )?;
                let name = String::from_utf8_lossy(&remote.stdout);
                let default = run(repo, &["config", "--get", "init.defaultBranch"])?;
                let configured = String::from_utf8_lossy(&default.stdout);
                [
                    name.trim().trim_start_matches("origin/"),
                    configured.trim(),
                    "main",
                    "master",
                ]
                .into_iter()
                .find(|n| !n.is_empty() && revision(repo, &format!("refs/heads/{n}")).is_ok())
                .ok_or_else(|| Fault::conflict("无法确定目标，请在仓库中切换到本地分支"))?
                .to_string()
            }
        };
        Ok(Workspace {
            base: revision(repo, &format!("refs/heads/{target}"))?,
            target,
            dirty_source: dirty(repo)?,
            ..Default::default()
        })
    }
    fn prepare(&self, repo: &Path, t: &Task, parent: Option<&Task>) -> Result<Workspace> {
        if !t.write_code {
            let dir = self.0.join("tasks").join(&t.id);
            prepare_dir(&dir)?;
            return Ok(Workspace {
                path: path(&dir)?.into(),
                ..t.workspace.clone()
            });
        }
        self.create_branch(repo, t, parent)
    }
    fn collect(&self, repo: &Path, t: &Task, parent: Option<&Task>) -> Result<Workspace> {
        if t.write_code {
            return Err(Fault::invalid("代码任务直接使用任务分支"));
        }
        let mut w = self.create_branch(repo, t, parent)?;
        w.collection = std::mem::replace(&mut w.path, t.workspace.path.clone());
        Ok(w)
    }

    fn checkpoint(&self, t: &Task) -> Result<String> {
        if !t.has_branch() {
            return Ok(String::new());
        }
        let dir = checkout(t)?;
        if dirty(dir)? {
            if !t.write_code {
                return Err(Fault::conflict("收取代码的目录有未提交改动，请先处理"));
            }
            git(dir, &["add", "--all"])?;
            if !run(dir, &["diff", "--cached", "--quiet", "--"])?
                .status
                .success()
            {
                git(
                    dir,
                    &["commit", "-m", &format!("Save task {} changes", t.id)],
                )?;
            }
        }
        revision(dir, "HEAD")
    }

    fn changes(&self, t: &Task) -> Result<(String, Vec<u8>)> {
        if !t.has_branch() {
            return Ok(("无代码改动".into(), vec![]));
        }
        let dir = checkout(t)?;
        let stats = git(
            dir,
            &["diff", "--stat", "--no-ext-diff", &t.workspace.base, "--"],
        )?;
        let patch = run(
            dir,
            &[
                "diff",
                "--no-ext-diff",
                "--no-color",
                &t.workspace.base,
                "--",
            ],
        )?;
        if !patch.status.success() {
            return Err(Fault::internal("生成改动详情失败"));
        }
        Ok((
            if stats.is_empty() {
                "无代码改动".into()
            } else {
                stats.chars().take(16000).collect()
            },
            patch.stdout,
        ))
    }

    fn integrate(&self, parent: &Task, child: &Task, checked: &str) -> Result<()> {
        if parent.project != child.project {
            return Err(Fault::invalid("跨项目任务不能合入父分支"));
        }
        if !child.has_branch() {
            return Ok(());
        }
        if child.workspace.target != parent.workspace.branch {
            return Err(Fault::conflict("子任务的合入目标与父分支不一致"));
        }
        verified(child, checked)?;
        merge(checkout(parent)?, checked)
    }
    fn sync_target(&self, repo: &Path, t: &Task) -> Result<String> {
        clean_target(repo, t)?;
        let target = revision(repo, &format!("refs/heads/{}", t.workspace.target))?;
        let dir = checkout(t)?;
        let incoming = revision(dir, "HEAD")?;
        if incoming == t.workspace.base || !ancestor(dir, &incoming, &target)? {
            merge(dir, &target)?;
        }
        Ok(target)
    }
    fn land(&self, repo: &Path, t: &Task, expected: &str, checked: &str) -> Result<()> {
        let dir = verified(t, checked)?;
        let branch_ref = format!("refs/heads/{}", t.workspace.target);
        if revision(repo, &branch_ref)? != expected {
            return Err(Fault::conflict("检查期间目标分支发生变化，请重新合入"));
        }
        if ancestor(dir, checked, expected)? {
            return Ok(());
        }
        if !ancestor(dir, expected, checked)? {
            return Err(Fault::conflict(
                "已检查的提交未包含最新目标分支，请重新合入",
            ));
        }
        if let Some(path) = clean_target(repo, t)? {
            if branch(&path)? != t.workspace.target || revision(&path, "HEAD")? != expected {
                return Err(Fault::conflict("目标工作副本已切换，请重新检查"));
            }
            return merge(&path, checked);
        }
        // 目标没有检出时，从已经包含目标的树建合并提交，再以旧版本为条件原子更新引用。
        let tree = git(dir, &["rev-parse", &format!("{checked}^{{tree}}")])?;
        let commit = git(
            repo,
            &[
                "commit-tree",
                &tree,
                "-p",
                expected,
                "-p",
                checked,
                "-m",
                &format!("Merge task {}", t.id),
            ],
        )?;
        git(repo, &["update-ref", &branch_ref, &commit, expected])?;
        Ok(())
    }
    fn incorporated(&self, repo: &Path, t: &Task, checked: &str) -> Result<bool> {
        if checked.is_empty() || revision(repo, checked)? != checked {
            return Err(Fault::conflict("无法确认检查时的提交，已保留原工作区"));
        }
        let target = revision(repo, &format!("refs/heads/{}", t.workspace.target))?;
        ancestor(repo, checked, &target)
    }
    fn clean(&self, repo: &Path, t: &Task, drop_branch: bool) -> Result<()> {
        if !t.workspace.merged || t.workspace.branch != format!("iwork/{}", t.id) {
            return Err(Fault::conflict("不清理未合入的分支"));
        }
        let dir = Path::new(t.branch_dir());
        if dir.is_dir() {
            checkout(t)?;
            git(repo, &["worktree", "remove", "--", t.branch_dir()])?;
        }
        let name = format!("refs/heads/{}", t.workspace.branch);
        if drop_branch
            && run(repo, &["show-ref", "--verify", "--quiet", &name])?
                .status
                .success()
        {
            let head = revision(repo, &name)?;
            if !ancestor(repo, &head, &format!("refs/heads/{}", t.workspace.target))? {
                return Err(Fault::conflict("分支上还有未合入的提交，已保留"));
            }
            git(repo, &["update-ref", "-d", &name, &head])?;
        }
        Ok(())
    }
}
