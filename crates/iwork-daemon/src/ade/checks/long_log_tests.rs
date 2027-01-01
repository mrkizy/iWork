use super::*;
use std::fs;

fn work() -> (tempfile::TempDir, Project, TaskWorkspaces, Files, Task) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("project");
    fs::create_dir(&repo).unwrap();
    for args in [
        &["init", "-b", "main"][..],
        &["config", "user.name", "Test"],
        &["config", "user.email", "test@localhost"],
        &["config", "commit.gpgSign", "false"],
        &["commit", "--allow-empty", "-m", "First"],
    ] {
        let output = std::process::Command::new("git")
            .args(args)
            .current_dir(&repo)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let project = Project {
        path: repo.to_string_lossy().into(),
        ..Default::default()
    };
    let spaces = TaskWorkspaces(tmp.path().join("iwork"));
    let files = Files(tmp.path().join("evidence"));
    let mut task = Task {
        id: "log-probe".into(),
        project: "p".into(),
        write_code: true,
        ..Default::default()
    };
    task.workspace = spaces.prepare(&repo, &task, None).unwrap();
    (tmp, project, spaces, files, task)
}

#[tokio::test]
async fn t7_i9_long_check_output_must_have_a_separate_artifact() {
    let (_tmp, mut project, spaces, files, task) = work();
    project.checks = vec![
        "echo begin; awk 'BEGIN { for(i=0;i<5400;i++) print i,\"-- verdict okay\" }'; echo end >&2"
            .into(),
    ];
    let report = validate(
        spaces,
        files.clone(),
        project,
        task,
        false,
        CancellationToken::new(),
    )
    .await
    .unwrap();
    assert!(
        files.0.join("attachments/sha256").exists(),
        "长检查没有留下任何独立制品"
    );
    assert!(report.evidence.checks.len() < 8192);
    assert!(!report.failed);
    let reference = report.evidence.check_log.unwrap();
    assert_eq!(reference.name, "checks.log");
    assert!(reference.size > 90000);
    let stored = String::from_utf8(files.read(&reference).unwrap()).unwrap();
    assert!(stored.contains("\nbegin\n"));
    assert!(stored.contains("\nend\n"));
    assert!(!stored.contains("awk"));
    let mut seen = 0;
    for row in stored.lines().filter(|s| s.ends_with(" -- verdict okay")) {
        assert_eq!(row, format!("{seen} -- verdict okay"));
        seen += 1;
    }
    assert_eq!(seen, 5400);
    fs::write(files.path(&reference.sha256).unwrap(), "damaged").unwrap();
    assert!(files.read(&reference).is_err());
}

#[tokio::test]
async fn t7_i9_failed_check_keeps_earlier_output_and_masks_both_streams() {
    let (_tmp, mut project, spaces, files, task) = work();
    project.checks=vec![
        "echo earlier; echo 'password=redact-me'; awk 'BEGIN { for(i=0;i<10000;i++) print i,\"line number block\" }'".into(),
        "echo 'Authorization: redact-me' >&2; echo broken >&2; exit 17".into(),
        "touch skipped".into(),
    ];
    let folder = PathBuf::from(task.branch_dir());
    let report = validate(
        spaces,
        files.clone(),
        project,
        task,
        false,
        CancellationToken::new(),
    )
    .await
    .unwrap();
    assert!(report.failed);
    assert!(!folder.join("skipped").exists());
    let summary = report.evidence.checks;
    assert!(summary.contains("broken") && summary.contains("17"));
    assert!(!summary.contains("redact-me") && !summary.contains("earlier"));
    let log = report.evidence.check_log.unwrap();
    let text = String::from_utf8(files.read(&log).unwrap()).unwrap();
    assert!(text.contains("earlier") && text.contains("broken"));
    assert!(text.contains("9999 line number block") && text.contains("17"));
    assert!(!text.contains("redact-me"));
}
