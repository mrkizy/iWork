"""生成旧版样本，核对升级结果，并让基线程序重新打开独立的回退副本。"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import sqlite3
import subprocess
from run import HERE, REPO

BASELINE = "c25ae20"


def baseline_test(path, test):
    source = path / "baseline"
    if not source.exists():
        source.mkdir()
        with subprocess.Popen(["git", "-C", REPO, "archive", BASELINE], stdout=subprocess.PIPE) as git:
            subprocess.run(["tar", "-xf", "-", "-C", source], stdin=git.stdout, check=True)
            if git.wait():
                raise RuntimeError("基线导出失败")
    shutil.copyfile(HERE / "legacy.rs", source / "crates/iwork-store/tests/legacy.rs")
    subprocess.run(["cargo", "test", "--locked", "-p", "iwork-store", "--test", "legacy",
                    "--", "--exact", test], cwd=source, check=True,
                   env=dict(os.environ, CARGO_TARGET_DIR=str(source / "target"),
                            CARGO_PROFILE_TEST_DEBUG="0", IWORK_LEGACY_FIXTURE=str(path)))


def seed(path):
    path.mkdir(mode=0o700)
    project = path / "MigrationLab"
    subprocess.run(["git", "init", "-b", "main", project], check=True)
    subprocess.run(["git", "-C", project, "-c", "user.name=ADE upgrade test",
                    "-c", "user.email=ade@example.invalid", "commit", "--allow-empty", "-m",
                    "Seed isolated upgrade repository"], check=True)
    baseline_test(path, "write_legacy_copy")
    if not (path / "original/iwork.db").is_file():
        raise RuntimeError("缺少旧版样本")
    (path / "original/.synthetic-fixture").touch(exist_ok=False)


def read(path):
    return sqlite3.connect(path.as_uri() + "?mode=ro", uri=True)


def digest(rows):
    h = hashlib.sha256()
    for row in rows:
        for field in row:
            content = field if isinstance(field, bytes) else repr(field).encode()
            h.update(len(content).to_bytes(8, "big"))
            h.update(content)
    return h.hexdigest()


def inspect(path, host):
    data = host / "data"
    backups = list((data / "backups").glob("before-ade-*.db"))
    assert len(backups) == 1, backups
    with read(path / "original/iwork.db") as old, read(data / "iwork.db") as new, read(backups[0]) as backup:
        n = old.execute("SELECT COUNT(*) FROM events").fetchone()[0]
        assert n > 0
        digests = []
        for db, version in ((old, "2"), (backup, "2"), (new, "3")):
            assert db.execute("PRAGMA integrity_check").fetchone() == ("ok",)
            assert db.execute("SELECT value FROM meta WHERE key='schema_version'").fetchone() == (version,)
            digests.append(digest(db.execute("SELECT * FROM events WHERE seq<=? ORDER BY seq", (n,))))
        assert len(set(digests)) == 1
        assert new.execute("SELECT COUNT(*) FROM commands WHERE command_id='ade:import:3'").fetchone() == (1,)
        assert backup.execute("SELECT state FROM approvals").fetchall() == [("pending",)]
        assert new.execute("SELECT state FROM approvals").fetchall() == [("voided",)]
        assert new.execute("SELECT state_kind FROM user_actions").fetchall() == [("voided",)]
        assert new.execute("SELECT state FROM outbox").fetchall() == [("cancelled",)]
        invalidated = ["approvals", "user_actions", "outbox"]
        pending = "SELECT decision FROM agents_md_drafts"
        if n == 14:  # 早期的无草稿样本，可再次核对其回退结果。
            assert not old.execute(pending).fetchall()
            assert not new.execute(pending).fetchall()
        else:
            assert n == 15
            assert old.execute(pending).fetchall() == [(None,)]
            assert backup.execute(pending).fetchall() == [(None,)]
            assert new.execute(pending).fetchall() == [("discard",)]
            invalidated.append("agents_md_drafts")
        # 宿主升级后还可在界面上新建其他任务，按原始对话的完整编号核对迁入集合。
        def original(kind):
            return {r[0] for r in old.execute("SELECT id FROM conversations WHERE kind=?", (kind,))}
        current = [json.loads(row[0]) for row in new.execute("SELECT value FROM ade_tasks")]
        tasks = [t for t in current if t["migrated"]]
        assert {t["id"] for t in tasks} == original("project")
        assert all(t["migrated"] == (t["creator"] == "migration") for t in current)
        assert not any(t["id"] in original("assistant_dm") for t in current)
        archives = [json.loads(row[0]) for row in new.execute(
            "SELECT value FROM ade_projection WHERE collection='archives'")]
        assert len(tasks) == 2 and len(archives) == 1
        assert {a["id"] for a in archives} == original("assistant_dm")
        assert all(t["title"] == "新对话" and t["goal"] == t["original"] for t in tasks)
        assert all("PRIVATE-" not in t["original"] for t in tasks)
        records = new.execute("SELECT data FROM ade_records WHERE task=?", (archives[0]["id"],)).fetchall()
        assert len(records) == 1 and "PRIVATE-" in json.loads(records[0][0])["message"]["text"]
        print(json.dumps(dict(source=BASELINE, legacy_events=n, events_sha256=digests[0],
                              match_original_and_backup=True, integrity="ok", migrated=len(tasks),
                              created_after_upgrade=len(current)-len(tasks),
                              statuses=sorted(t["status"] for t in tasks), private=len(archives),
                              workspaces=sum(bool(t["workspace"]["path"]) for t in tasks),
                              invalidated=invalidated, migrations=1)))


def rollback(path, host):
    inspect(path, host)
    backup, = (host / "data/backups").glob("before-ade-*.db")
    dest = path / "rollback"
    dest.mkdir(mode=0o700)
    shutil.copyfile(backup, dest / "iwork.db")
    baseline_test(path, "reopen_rollback_copy")


if __name__ == "__main__":
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["seed", "inspect", "rollback"])
    parser.add_argument("fixture", type=Path)
    parser.add_argument("host", type=Path, nargs="?")
    args = parser.parse_args()
    if args.action == "seed":
        seed(args.fixture.resolve())
    elif args.host is None:
        parser.error("需要已迁移副本的宿主目录")
    else:
        {"inspect": inspect, "rollback": rollback}[args.action](args.fixture.resolve(), args.host.resolve())
