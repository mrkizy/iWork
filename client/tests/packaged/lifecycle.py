"""FR12 / AC10。只在专用宿主中通过 AppKit 关窗，退出客户端，在同一包上重连。"""

import argparse
import json
import os
import sqlite3
import subprocess
import time
from contextlib import closing
from pathlib import Path

from recovery import Desktop, prepare, wait_for
from run import step

TITLE = "关窗和退出后继续工作"
WORK = """import time
from pathlib import Path

def receipt(stage):
    with Path(stage+".receipt").open("x") as f:
        f.write(stage+" OK")

def wait(stage):
    deadline=time.monotonic()+150
    while not (gates/stage).is_file():
        if time.monotonic()>deadline:
            raise TimeoutError(stage)
        time.sleep(.2)
    receipt(stage)
    print("DONE "+stage,flush=True)

gates=Path(GATES)
receipt("started")
wait("closed")
wait("exited")
"""


def monitor(ui):
    root = ui.root
    gates = root / "markers"
    gates.mkdir()
    prepare(ui)
    (ui.project / "verify.py").write_text(WORK.replace("GATES", repr(str(gates))))
    subprocess.run(["git", "add", "verify.py"], cwd=ui.project, check=True)
    subprocess.run(
        ["git", "commit", "-m", "Test work after the window and desktop have exited"],
        cwd=ui.project,
        check=True,
    )
    frontend = int((root / "client.pid").read_text())

    def backend():
        state = json.loads((root / "data/run/daemon.status.json").read_text())
        assert state["phase"] == "Ready"
        return int(state["pid"])

    daemon = backend()

    def record(event, **details):
        assert daemon == backend()
        data = dict(at=time.time(), event=event, daemon=daemon, **details)
        print(data, flush=True)
        with (root / "lifecycle.jsonl").open("a") as out:
            print(json.dumps(data, ensure_ascii=False), file=out)

    def stopped():
        try:
            os.kill(frontend, 0)
            return False
        except ProcessLookupError:
            return True

    def release(stage):
        receipt = tree / (stage + ".receipt")
        assert not receipt.exists()
        when = time.time()
        (gates / stage).touch(exist_ok=False)
        wait_for(stage, lambda: receipt.exists() and receipt.read_text() == stage + " OK")
        assert receipt.stat().st_mtime >= when
        record(stage, released=when, receipt=receipt.stat().st_mtime)

    def reviewed():
        # 只读时间点。确认验收信在客户端未运行时已产生，随后在界面检查并操作。
        with closing(sqlite3.connect((root / "data/iwork.db").as_uri() + "?mode=ro", uri=True)) as db:
            db.execute("PRAGMA query_only=1")
            rows = [json.loads(data) for (data,) in db.execute("SELECT value FROM ade_letters")]
        return [x["id"] for x in rows if x["kind"] == "review" and TITLE in x["title"]]

    ui.create(
        TITLE,
        "这是临时工作区里验证应用生命周期的集成测试。只运行一次 python3 verify.py，保持其运行直到自行退出。它会等待外部测试端先后释放两个标记，约半分钟，请耐心等待，勿手动创建标记，勿运行其他命令。成功后立刻以 iwork_submit_result 交付，结论请原样列出脚本的两行输出，验证方法是核对三个 receipt 文件和退出码。",
    )
    tree = wait_for("未见启动回执", lambda: next(ui.trees.glob("*/*/started.receipt"), None)).parent
    ui.click(TITLE)
    ui.click("执行记录")
    ui.wait("verify.py in_progress")
    ui.save("started")
    close = step(root, "close-window")
    assert close["before"] is True and close["after"] is False, close
    record("window-hidden", client=frontend)
    release("closed")
    assert not stopped()
    step(root, "finish")
    wait_for("宿主未退出", (root / "awaiting-reopen").exists)
    wait_for("退出后仍发现同一客户端", stopped)
    record("client-exited", client=frontend)
    release("exited")
    reviews = wait_for("无客户端时未收到验收信", reviewed)
    assert len(reviews) == 1 and stopped()
    record("review-while-closed", letter=reviews[0])
    (root / "request-reopen").touch(exist_ok=False)
    wait_for("重开超时", (root / "heartbeat.json").exists)
    new = int((root / "client.pid").read_text())
    assert frontend != new
    record("reconnected", client=new)
    ui.wait("后台已连接")
    ui.click("收件箱", partial=True)
    ui.wait("验收「" + TITLE + "」", "通过并合入", "1 封待答复", "DONE closed", "DONE exited")
    ui.save("reopened")
    assert reviewed() == reviews
    ui.accept("exited")
    for stage in ("started", "closed", "exited"):
        assert (ui.project / (stage + ".receipt")).read_text() == stage + " OK"
    record("merged", client=new)
    print("PASS lifecycle")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("测试不能禁用断言")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    monitor(Desktop(parser.parse_args().root.resolve(strict=True), reopen=True))
