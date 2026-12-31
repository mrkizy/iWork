//! 用真实临时仓库核对检出、交付和用户目标分支。
use iwork_domain::ade::Task;
use iwork_ports::ade::Workspaces;
use iwork_vcs_git::TaskWorkspaces;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn setup() -> (tempfile::TempDir, PathBuf, TaskWorkspaces) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("checkout");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-b", "main"]);
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@localhost"]);
    git(&repo, &["config", "commit.gpgSign", "false"]);
    fs::write(repo.join("feature"), "base").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-m", "Seed"]);
    let spaces = TaskWorkspaces(tmp.path().join("iwork"));
    (tmp, repo, spaces)
}
fn task(dir: &Path, spaces: &TaskWorkspaces, id: &str, parent: Option<&Task>) -> Task {
    let mut t = Task {
        id: id.into(),
        project: "p".into(),
        write_code: true,
        ..Default::default()
    };
    t.workspace = spaces.prepare(dir, &t, parent).unwrap();
    t
}
fn write(t: &Task, text: &str) {
    fs::write(Path::new(&t.workspace.path).join("feature"), text).unwrap();
}

#[test]
fn t5_t7_t8_parallel_edits_survive_conflict_and_can_be_resubmitted() {
    let (_tmp, repo, spaces) = setup();
    let parent = task(&repo, &spaces, "parent", None);
    write(&parent, "shared");
    spaces.checkpoint(&parent).unwrap();
    let mut a = task(&repo, &spaces, "a", Some(&parent));
    let mut b = task(&repo, &spaces, "b", Some(&parent));
    let root = Path::new(&parent.workspace.path);
    assert_eq!(
        fs::read_to_string(Path::new(&a.workspace.path).join("feature")).unwrap(),
        "shared"
    );
    write(&a, "a");
    write(&b, "b");
    spaces.checkpoint(&a).unwrap();
    spaces.checkpoint(&b).unwrap();
    spaces.integrate(&parent, &a).unwrap();
    let before = git(root, &["rev-parse", "HEAD"]);
    assert_eq!(
        git(root, &["rev-list", "--parents", "-n1", "HEAD"])
            .split_whitespace()
            .count(),
        3
    );
    let error = spaces.integrate(&parent, &b).unwrap_err();
    assert!(error.message.contains("feature"), "{error}");
    assert_eq!(before, git(root, &["rev-parse", "HEAD"]));
    assert!(git(root, &["status", "--porcelain"]).is_empty());
    assert_eq!(fs::read_to_string(root.join("feature")).unwrap(), "a");
    assert_eq!(
        fs::read_to_string(Path::new(&b.workspace.path).join("feature")).unwrap(),
        "b"
    );
    let b_path = Path::new(&b.workspace.path);
    let conflict = Command::new("git")
        .args(["merge", "--no-edit", "iwork/parent"])
        .current_dir(b_path)
        .output()
        .unwrap();
    assert!(!conflict.status.success());
    write(&b, "both");
    spaces.checkpoint(&b).unwrap();
    spaces.integrate(&parent, &b).unwrap();
    assert_eq!(fs::read_to_string(root.join("feature")).unwrap(), "both");
    assert_eq!(fs::read_to_string(repo.join("feature")).unwrap(), "base");
    for t in [&mut a, &mut b] {
        t.workspace.merged = true;
        spaces.clean(&repo, t, false).unwrap();
        assert!(!Path::new(&t.workspace.path).exists());
    }
}

#[test]
fn t9_captured_root_ignores_dirty_files_and_rejects_concurrent_target_changes() {
    let (_tmp, repo, spaces) = setup();
    fs::write(repo.join("untracked"), "not in task").unwrap();
    let mut t = Task {
        id: "root".into(),
        write_code: true,
        project: "p".into(),
        workspace: spaces.capture(&repo).unwrap(),
        ..Default::default()
    };
    assert!(t.workspace.dirty_source);
    t.workspace = spaces.prepare(&repo, &t, None).unwrap();
    let dir = Path::new(&t.workspace.path);
    assert!(!dir.join("untracked").exists());
    write(&t, "new");
    spaces.checkpoint(&t).unwrap();
    assert!(spaces.sync_target(&repo, &t).is_err());
    assert!(spaces.clean(&repo, &t, true).is_err());
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-m", "Change target"]);
    let expected = spaces.sync_target(&repo, &t).unwrap();
    assert!(dir.join("untracked").exists());
    git(
        &repo,
        &["commit", "--allow-empty", "-m", "Concurrent update"],
    );
    assert!(spaces.land(&repo, &t, &expected).is_err());
    let now = spaces.sync_target(&repo, &t).unwrap();
    spaces.land(&repo, &t, &now).unwrap();
    assert_eq!(fs::read_to_string(repo.join("feature")).unwrap(), "new");
    t.workspace.merged = true;
    spaces.clean(&repo, &t, true).unwrap();
    assert!(!dir.exists());
    assert!(git(&repo, &["branch", "--list", "iwork/root"]).is_empty());
}

#[test]
fn t9_non_current_target_updates_without_switching_user_branch() {
    let (_tmp, repo, spaces) = setup();
    let t = task(&repo, &spaces, "root", None);
    write(&t, "delivered");
    spaces.checkpoint(&t).unwrap();
    git(&repo, &["switch", "-c", "another"]);
    fs::write(repo.join("local"), "uncommitted").unwrap();
    let target = spaces.sync_target(&repo, &t).unwrap();
    spaces.land(&repo, &t, &target).unwrap();
    assert_eq!(git(&repo, &["show", "main:feature"]), "delivered");
    assert_eq!(git(&repo, &["branch", "--show-current"]), "another");
    assert_eq!(
        fs::read_to_string(repo.join("local")).unwrap(),
        "uncommitted"
    );
}

#[test]
fn t5_t7_non_code_parent_keeps_its_session_dir_and_collects_changes() {
    let (_tmp, repo, spaces) = setup();
    let mut parent = Task {
        id: "plan".into(),
        project: "p".into(),
        ..Default::default()
    };
    parent.workspace = spaces.prepare(&repo, &parent, None).unwrap();
    let session = parent.workspace.path.clone();
    assert!(Path::new(&session).ends_with("tasks/plan"));
    assert!(parent.workspace.branch.is_empty());
    let child = Task {
        id: "first".into(),
        project: "p".into(),
        parent: parent.id.clone(),
        write_code: true,
        ..Default::default()
    };
    assert!(
        spaces.prepare(&repo, &child, Some(&parent)).is_err(),
        "不可绕过上级从用户分支开工"
    );

    parent.workspace = spaces.collect(&repo, &parent, None).unwrap();
    assert_eq!(parent.workspace.path, session);
    assert_eq!(parent.workspace.branch, "iwork/plan");
    assert!(!Path::new(&session).join(".git").exists());
    let first = task(&repo, &spaces, "first", Some(&parent));
    write(&first, "updated by child");
    spaces.checkpoint(&first).unwrap();
    spaces.integrate(&parent, &first).unwrap();
    let next = task(&repo, &spaces, "next", Some(&parent));
    assert_eq!(
        fs::read_to_string(Path::new(&next.workspace.path).join("feature")).unwrap(),
        "updated by child"
    );
    assert_eq!(fs::read_to_string(repo.join("feature")).unwrap(), "base");
    assert!(spaces.changes(&parent).unwrap().0.contains("feature"));
    assert_eq!(
        parent.workspace.path,
        spaces.prepare(&repo, &parent, None).unwrap().path
    );
    let target = spaces.sync_target(&repo, &parent).unwrap();
    spaces.land(&repo, &parent, &target).unwrap();
    parent.workspace.merged = true;
    spaces.clean(&repo, &parent, true).unwrap();
    assert!(Path::new(&session).is_dir());
    assert!(!Path::new(&parent.workspace.collection).exists());
    assert_eq!(
        fs::read_to_string(repo.join("feature")).unwrap(),
        "updated by child"
    );
}
