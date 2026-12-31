"""只在 load.py 新建的专用仓库内，从界面合入已逐份检查的测试任务。"""

import json
import sqlite3
import subprocess
import sys
import time
from pathlib import Path

from load import CASES, git, ready, step


def land(root, n):
    if n not in (4, 16) or not (root / "heartbeat.json").exists():
        raise ValueError("批次或宿主不正确")
    project = root / "work" / f"TextMetrics{n}"
    barrier = root / f"sync{n}"
    if (
        not barrier.is_dir()
        or git(project, "remote")
        or git(project, "config", "--local", "user.name") != "iWork load test"
        or git(project, "branch", "--show-current") != "main"
    ):
        raise ValueError("不是专用负载测试仓库")
    with sqlite3.connect((root / "data/iwork.db").as_uri() + "?mode=ro", uri=True) as db:
        tasks = [json.loads(x) for (x,) in db.execute("select value from ade_tasks")]
    expected = {f"{n}路 {j:02d} {case[0]}": j for j, case in enumerate(CASES[: n + 1], 1)}
    tasks = [t for t in tasks if t["title"] in expected]
    if len(tasks) != len(expected) or {t["title"] for t in tasks} != expected.keys():
        raise ValueError("任务数量、标题或编号不匹配")
    waiting = {}
    for t in tasks:
        if t["status"] == "completed" and t["workspace"]["merged"]:
            continue
        if t["status"] != "review_ready":
            raise ValueError(f"{t['title']} 尚未就绪")
        j = expected[t["title"]]
        space = Path(t["workspace"]["path"])
        name = f"clean_{j:02d}.py"
        if (
            root / "work/worktrees" not in space.resolve().parents
            or space.name != t["id"]
            or git(space, "branch", "--show-current") != "iwork/" + t["id"]
            or git(space, "diff", "--name-only", t["workspace"]["base"], "HEAD") != name
            or git(space, "status", "--porcelain")
            or (space / name).is_symlink()
        ):
            raise ValueError(f"{name} 工作区不满足条件")
        subprocess.run([sys.executable, "-B", "verify.py", str(j)], cwd=space, check=True)
        waiting[t["title"]] = (name, git(space, "rev-parse", "HEAD"))
    step(root, "click", name="收件箱", partial=True, n=1)
    while waiting:
        ready(root, "通过并合入")
        page = step(root, "dump")["page"]
        (title,) = [
            key
            for key, (name, commit) in waiting.items()
            if commit in page["text"]
            and f"验收「{key}」" in page["text"]
            and name in page["text"]
            and project.name in page["text"]
        ]
        name, commit = waiting.pop(title)
        before = git(project, "rev-parse", "HEAD")
        result = step(root, "click", name="通过并合入")
        deadline = time.monotonic() + 90
        while not (project / name).is_file() or git(project, "rev-parse", "HEAD") == before:
            if time.monotonic() >= deadline:
                raise TimeoutError(title)
            time.sleep(0.3)
        revision = git(project, "rev-parse", "HEAD")
        git(project, "merge-base", "--is-ancestor", commit, revision)
        print(
            json.dumps(
                dict(title=title, step=result["step"], before=before, task=commit, after=revision),
                ensure_ascii=False,
            ),
            flush=True,
        )
    subprocess.run([sys.executable, "-B", "verify.py"], cwd=project, check=True)


if __name__ == "__main__":
    land(Path(sys.argv[1]).resolve(strict=True), int(sys.argv[2]))
