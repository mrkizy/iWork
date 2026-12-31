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
fn head(t: &Task) -> String {
    git(Path::new(t.branch_dir()), &["rev-parse", "HEAD"])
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
    spaces.integrate(&parent, &a, &head(&a)).unwrap();
    let before = git(root, &["rev-parse", "HEAD"]);
    assert_eq!(
        git(root, &["rev-list", "--parents", "-n1", "HEAD"])
            .split_whitespace()
            .count(),
        3
    );
    let error = spaces.integrate(&parent, &b, &head(&b)).unwrap_err();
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
    spaces.integrate(&parent, &b, &head(&b)).unwrap();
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
    assert!(spaces.land(&repo, &t, &expected, &head(&t)).is_err());
    let now = spaces.sync_target(&repo, &t).unwrap();
    spaces.land(&repo, &t, &now, &head(&t)).unwrap();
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
    spaces.land(&repo, &t, &target, &head(&t)).unwrap();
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
    spaces.integrate(&parent, &first, &head(&first)).unwrap();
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
    spaces
        .land(&repo, &parent, &target, &head(&parent))
        .unwrap();
    parent.workspace.merged = true;
    spaces.clean(&repo, &parent, true).unwrap();
    assert!(Path::new(&session).is_dir());
    assert!(!Path::new(&parent.workspace.collection).exists());
    assert_eq!(
        fs::read_to_string(repo.join("feature")).unwrap(),
        "updated by child"
    );
}

#[test]
fn t9_resuming_a_successful_landing_does_not_create_any_more_commits() {
    let (_tmp, repo, spaces) = setup();
    let t = task(&repo, &spaces, "landed", None);
    write(&t, "landed");
    spaces.checkpoint(&t).unwrap();
    let target = spaces.sync_target(&repo, &t).unwrap();
    spaces.land(&repo, &t, &target, &head(&t)).unwrap();
    let after = git(&repo, &["rev-parse", "HEAD"]);
    let child_before = git(Path::new(&t.workspace.path), &["rev-parse", "HEAD"]);
    let again = spaces.sync_target(&repo, &t).unwrap();
    spaces.land(&repo, &t, &again, &head(&t)).unwrap();
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), after);
    assert_eq!(
        git(Path::new(&t.workspace.path), &["rev-parse", "HEAD"]),
        child_before
    );
}

#[test]
fn t7_no_unchecked_child_edits_are_lost_or_sent_to_parent() {
    let (_tmp, repo, spaces) = setup();
    let parent = task(&repo, &spaces, "parent", None);
    let child = task(&repo, &spaces, "child", Some(&parent));
    write(&child, "checked");
    spaces.checkpoint(&child).unwrap();
    write(&child, "generated during checks");
    let dir = Path::new(&parent.workspace.path);
    let stable = git(dir, &["rev-parse", "HEAD"]);
    assert!(spaces.integrate(&parent, &child, &head(&child)).is_err());
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), stable);
    assert_eq!(
        fs::read_to_string(Path::new(&child.workspace.path).join("feature")).unwrap(),
        "generated during checks"
    );
}

#[test]
fn t9_verified_revision_is_pinned_and_reconciled_by_ancestry() {
    let (_tmp, repo, spaces) = setup();
    let t = task(&repo, &spaces, "verified", None);
    write(&t, "first");
    let checked = spaces.checkpoint(&t).unwrap();
    let expected = spaces.sync_target(&repo, &t).unwrap();
    write(&t, "changed during check");
    let latest = spaces.checkpoint(&t).unwrap();
    assert!(spaces.land(&repo, &t, &expected, &checked).is_err());
    assert!(!spaces.incorporated(&repo, &t, &checked).unwrap());
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), expected);
    assert!(spaces.incorporated(&repo, &t, "").is_err());
    spaces.land(&repo, &t, &expected, &latest).unwrap();
    git(&repo, &["commit", "--allow-empty", "-m", "another change"]);
    assert!(spaces.incorporated(&repo, &t, &latest).unwrap());
    assert_eq!(
        fs::read_to_string(repo.join("feature")).unwrap(),
        "changed during check"
    );
}

#[test]
fn t7_integrating_is_bound_to_the_checked_revision_and_the_intended_parent() {
    let (_tmp, repo, spaces) = setup();
    let p = task(&repo, &spaces, "p", None);
    let other = task(&repo, &spaces, "other", None);
    let c = task(&repo, &spaces, "child", Some(&p));
    write(&c, "checked");
    let checked = spaces.checkpoint(&c).unwrap();
    assert!(spaces.integrate(&other, &c, &checked).is_err());
    write(&c, "new");
    let new = spaces.checkpoint(&c).unwrap();
    assert!(spaces.integrate(&p, &c, &checked).is_err());
    assert!(!spaces.incorporated(&repo, &c, &new).unwrap());
    spaces.integrate(&p, &c, &new).unwrap();
    assert!(spaces.incorporated(&repo, &c, &new).unwrap());
    assert_eq!(fs::read_to_string(repo.join("feature")).unwrap(), "base");
}
