"""A-4。在 lifecycle.py 的专用宿主验证删除已合入与未合入的记录。"""

import argparse
import hashlib
import json
import os
import sqlite3
import stat
import subprocess
import time
import uuid
from contextlib import closing
from datetime import datetime, timezone
from pathlib import Path

from lifecycle import TITLE, wait_for
from recovery import Desktop

UNMERGED = "保留未合入的工作区"


def vendor_record(task):
    # 不读取厂商文件，也不检查其他会话。只匹配本次测试使用的厂商编号。
    session = task["session"]
    assert str(uuid.UUID(session)) == session and task["vendor"] == "codex"
    home = Path(os.environ.get("CODEX_HOME") or Path.home() / ".codex")
    days = set()
    for stamp in (task["created"], task["ended"]):
        instant = datetime.fromtimestamp(stamp / 1000, tz=timezone.utc)
        days.update([instant.date(), instant.astimezone().date()])
    matches = []
    for day in days:
        parent = home / "sessions" / day.strftime("%Y/%m/%d")
        matches.extend(parent.glob(f"rollout-*-{session}.jsonl"))
    assert len(matches) == 1, "无法唯一确认专用测试任务的原厂文件"
    info = matches[0].lstat()
    assert stat.S_ISREG(info.st_mode)
    return dict(
        session_sha256=hashlib.sha256(session.encode()).hexdigest(),
        device=info.st_dev,
        inode=info.st_ino,
        size=info.st_size,
        modified=info.st_mtime_ns,
        changed=info.st_ctime_ns,
    )


def tree_snapshot(repo):
    def git(*args):
        return subprocess.check_output(["git", "-C", repo, *args])

    return dict(
        head=git("rev-parse", "HEAD").decode().strip(),
        refs=hashlib.sha256(git("show-ref")).hexdigest(),
        status=git("status", "--porcelain").decode().strip(),
        files={
            p.name: hashlib.sha256(p.read_bytes()).hexdigest()
            for p in repo.iterdir()
            if p.is_file() and p.name != ".git"
        },
    )


def check(root):
    if not (root / "allow-reopen-test").is_file() or not (root / "first-steps").is_dir():
        raise ValueError("仅限独立的客户端重开测试")
    li = json.loads((root / "lifecycle.jsonl").read_text().splitlines()[-1])
    assert li["event"] == "merged" and int((root / "client.pid").read_text()) == li["client"]
    ui = Desktop(root, reopen=True)
    verify(ui, TITLE, True)
    unmerged(ui)


def unmerged(ui):
    assert (ui.root / "history-after.json").is_file()
    ui.click("总入口")
    ui.create(
        UNMERGED,
        "请只在当前任务工作区运行一次 python3 probe.py kept 0 。提交成果时写明打印的内容、退出码和如何验证 kept.receipt。不要自行提交或合入，不访问其他目录。",
    )
    ui.click("收件箱", partial=True)
    ui.wait("验收「" + UNMERGED + "」", "通过但不合入")
    ui.save("before-keep")
    ui.click("通过但不合入")
    ui.wait("0 封待答复")
    ui.save("kept")
    verify(ui, UNMERGED, False)


def verify(ui, title, merged):
    root = ui.root
    uri = (root / "data/iwork.db").as_uri() + "?mode=ro"
    with closing(sqlite3.connect(uri, uri=True)) as db:
        rows = [json.loads(v) for (v,) in db.execute("SELECT value FROM ade_tasks")]
        assert len(rows) == 1
        task = rows[0]
        assert (
            task["title"] == title
            and task["status"] == "completed"
            and task["workspace"]["merged"] is merged
        )
        probe = db.execute(
            "SELECT json_extract(CAST(data AS TEXT),'$.message.text') FROM ade_records WHERE task=? AND instr(CAST(data AS TEXT),?)>0",
            (task["id"], "verify.py in_progress" if merged else "probe.py kept 0 in_progress"),
        ).fetchone()
        assert probe
        needle = probe[0].split()[0]
    assert needle not in task["goal"] and len(needle) > 8
    project = root / "work/ArcLab"
    tree = Path(task["workspace"]["path"]).resolve()
    assert tree == root / "work" / "worktrees" / task["project"] / task["id"]

    def record(label):
        state = dict(vendor=vendor_record(task), project=tree_snapshot(project))
        for stage in ("started", "closed", "exited"):
            assert (
                state["project"]["files"][stage + ".receipt"]
                == hashlib.sha256((stage + " OK").encode()).hexdigest()
            )
        branches = subprocess.check_output(
            ["git", "branch", "--format=%(refname:short)"], cwd=project, text=True
        ).splitlines()
        if merged:
            assert not tree.exists(), "已合入工作区尚未清理"
            assert branches == ["main"]
        else:
            assert set(branches) == {"main", "iwork/" + task["id"]}
            assert "kept.receipt" not in state["project"]["files"]
            state["worktree"] = tree_snapshot(tree)
            assert state["worktree"]["files"]["kept.receipt"] == hashlib.sha256(b"kept OK").hexdigest()
            label = "unmerged-" + label
        (root / f"history-{label}.json").write_text(json.dumps(state, indent=2) + "\n")
        return state

    before = record("before")

    act, click = ui.act, ui.click
    click("任务树")
    click("历史")

    def search(value):
        act("fill", name="搜索任务和执行记录", value=value)

    search(needle)

    def found():
        controls = act("dump")["controls"]
        return any(c["name"] == title for c in controls) and any(
            title in c["name"] and c["name"] != title for c in controls
        )

    wait_for("记录中的工具调用编号没有匹配到测试任务", found, 15)
    act("shot")
    click(title)
    click("执行记录")
    wait_for("查到错误的执行记录", lambda: needle in act("dump")["text"], 15)
    act("shot")
    click("删除记录")
    page = act("dump")
    assert "删除任务记录？" in page["text"] and "厂商会话文件保持原样" in page["text"]
    act("shot")
    confirm = [x for x in page["controls"] if x["name"] == "删除记录"]
    assert 1 <= len(confirm) <= 2
    click("删除记录", n=len(confirm))
    wait_for("任务仍可见", lambda: title not in act("dump")["text"], 20)
    click("总入口")
    click("任务树")
    click("历史")
    search(needle)
    time.sleep(1)
    last = act("dump")
    assert title not in last["text"] and "没有符合条件的任务" in last["text"]
    act("shot")
    assert before == record("after")
    print("PASS history")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("测试不能禁用断言")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    check(parser.parse_args().root.resolve(strict=True))
