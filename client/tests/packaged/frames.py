"""Linux 发布目录的可见窗口计时。只用合成压力库，不把空载结果当作并发验收。"""

import argparse
import json
import math
import os
import sqlite3
import subprocess
import sys
import time
from contextlib import closing
from pathlib import Path

from run import step

CASES = (("baseline", 240), ("zoom", 300), ("history", 60), ("scroll", 180), ("type", 150))


def quantiles(samples):
    if not samples or not all(math.isfinite(x) and x >= 0 for x in samples):
        raise ValueError("没有得到有效的计时样本")
    data = sorted(samples)
    return dict(
        count=len(data),
        maximum=data[-1],
        **{f"p{q}": data[math.ceil(q * len(data) / 100) - 1] for q in (50, 95, 99)},
    )


def frame_state(response):
    """仅返回合成测量的计数和时间，不输出页面或环境。"""
    data = response["metrics"]
    flags = ("test", "target", "changed", "screen", "duration", "stopped", "hidden", "visibility", "complete")
    return {
        "step": response["step"],
        "visible": response.get("visible"),
        "trace": response.get("trace"),
        **{key: data.get(key) for key in flags},
        "counts": {name: len(data[name]) for name in ("frames", "shown", "actions")},
        "first": data["frames"][:6],
        "last": data["frames"][-6:],
    }


def inspect_focus(root, response):
    """隔离 CI 桌面在基线已失败后才做对照。先后两份数据均不改变原结果。"""
    print("original", json.dumps(frame_state(response)), flush=True)
    if os.getenv("GITHUB_ACTIONS") != "true" or root != Path(os.environ["RUNNER_TEMP"]) / "ade-frames":
        return
    if response["metrics"]["test"] != "baseline":
        return
    pid = (root / "client.pid").read_text().strip()
    if not pid.isdecimal() or Path(f"/proc/{pid}/exe").resolve(strict=True) != root / "iwork/iwork-client":
        raise RuntimeError("进程不属于该基准宿主")

    def x(*args):
        return subprocess.run(["xdotool", *args], capture_output=True, text=True, timeout=6)

    def active():
        return x("getactivewindow", "getwindowpid").stdout.strip() == pid

    search = x("search", "--onlyvisible", "--pid", pid).stdout.split()
    print("x11", {"owned_visible": len(search), "active": active()}, flush=True)
    if len(search) != 1 or not search[0].isdecimal():
        return
    wid = search[0]
    if x("getwindowpid", wid).stdout.strip() != pid:
        raise RuntimeError("测试窗口所属进程已变更")
    x("windowactivate", "--sync", wid).check_returncode()
    x("windowfocus", "--sync", wid).check_returncode()
    time.sleep(0.65)
    print("focused", active(), flush=True)
    repeat = step(root, "measure", test="baseline", count=240)
    print("after focus", json.dumps(frame_state(repeat)), flush=True)


def summarize(response, test, count):
    m = response["metrics"]
    if (
        not response.get("visible")
        or m["visibility"] != "visible"
        or m["hidden"] != 0
        or m["test"] != test
        or m.get("error")
        or m["stopped"]
        or not m["complete"]
        or m["target"] != count
        or m["changed"] != count
        or len(m["actions"]) != count
        or len(m["shown"]) != count
        or len(m["frames"]) < count
        or (test != "history" and len(m["frames"]) != count)
    ):
        raise ValueError(f"{test} 不能计为有效样本，请核对步骤 {response['step']}。{m.get('error', '')}")
    timing = {key: quantiles(m[key]) for key in ["actions", "frames", "shown"]}
    return dict(test=test, unit="ms", step=response["step"], screen=m["screen"], **timing)


def measure(root, client):
    deadline = time.monotonic() + 120
    while time.monotonic() < deadline:
        if client.poll() is not None:
            raise RuntimeError("桌面宿主提前退出")
        if (root / "client.pid").is_file():
            text = step(root, "dump")["page"]["text"]
            if "季度报告" in text and "后台已连接" in text:
                break
        time.sleep(0.5)
    else:
        raise TimeoutError("未能打开基准样本")

    def click(name):
        step(root, "click", name=name, n=1)
        time.sleep(0.65)

    report = dict(
        platform=sys.platform,
        concurrent_turns=0,
        nodes=500,
        history_rows=100_000,
        hashes=json.loads((root / "hashes.json").read_text()),
        results=[],
        over=[],
    )

    def record(test, count):
        response = step(root, "measure", test=test, count=count)
        try:
            result = summarize(response, test, count)
        except ValueError:
            try:
                inspect_focus(root, response)
            except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as exc:
                print("无法完成窗口对照", type(exc).__name__, flush=True)
            raise
        print("valid", json.dumps(frame_state(response)), flush=True)
        print(json.dumps(result, ensure_ascii=False), flush=True)
        report["results"].append(result)

        def check(key, field, limit):
            value = result[key][field]
            if value > limit:
                line = f"{test}.{key}.{field} {value:.2f} ms > {limit} ms"
                print(f"::warning::空载诊断超出参考值 {line}")
                report["over"].append(line)

        if test == "zoom":
            check("frames", "p95", 16.7)
        if test == "scroll":
            check("frames", "p95", 16.7)
            check("frames", "p99", 33)
            check("frames", "maximum", 100)
        if test == "type":
            check("shown", "p95", 50)
        if test == "history":
            check("shown", "p95", 200)

    click("任务树")
    for test, n in CASES:
        if test == "scroll":
            click("核实报告第 0 节")
            click("执行记录")
            time.sleep(1.5)
        record(test, n)
        time.sleep(0.5)
    (root / "frames.json").write_text(json.dumps(report, indent=2) + "\n")


def launch(root, package, fixture):
    if not sys.platform.startswith("linux") or not os.environ.get("DISPLAY"):
        raise ValueError("需要单独的 Linux 测试桌面")
    if root.exists() or root.is_symlink():
        raise ValueError("请使用全新的测试目录")
    db = fixture / "iwork.db"
    if (
        not (fixture / ".synthetic-fixture").is_file()
        or db.is_symlink()
        or any(fixture.glob("iwork.db-*"))
    ):
        raise ValueError("请提供已关闭的合成库")
    with closing(sqlite3.connect(db.as_uri() + "?immutable=1", uri=True)) as conn:
        for table, count in (("ade_tasks", 500), ("ade_records", 100_000)):
            if conn.execute(f"SELECT count(*) FROM {table}").fetchone()[0] != count:
                raise ValueError(f"样本规模不符 {table}")
    host = Path(__file__).with_name("linux.py")
    with subprocess.Popen([sys.executable, host, root, package, fixture]) as proc:
        try:
            measure(root, proc)
            step(root, "finish")
        finally:
            if (root / "client.pid").is_file() and proc.poll() is None:
                (root / "stop").touch()
            if proc.wait(timeout=60):
                raise RuntimeError(f"测试宿主退出码为 {proc.returncode}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("root", "package", "fixture"):
        parser.add_argument(key, type=Path)
    opt = parser.parse_args()
    launch(opt.root.resolve(), opt.package.resolve(strict=True), opt.fixture.resolve(strict=True))
