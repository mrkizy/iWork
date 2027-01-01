"""macOS 实包从客户端启动后台，保留同一后台，重开应用并校验可见的原生输入。"""
import ctypes
import json
import math
import os
from pathlib import Path
import signal
from concurrent.futures import ThreadPoolExecutor
import sys
import time

import native_timing
from run import stage, exercise


def timing(result):
    proof = native_timing.summary(result)
    rows = result["metrics"]["rows"]
    created = result["created"]
    ready = result["ready"]
    displayed = rows[1]["captured"]
    if (not result["restoring"] or not math.isfinite(displayed)
            or not 0 < created <= result["entered"] <= ready <= rows[0]["captured"] < displayed):
        raise ValueError("没有核实原场景或启动时序")
    return dict(pid=result["pid"], created=created, pixels_changed=proof["pixels_changed"],
                entered_ms=(result["entered"] - created) * 1000, ready_ms=(ready - created) * 1000,
                time_ms=(displayed - created) * 1000)


def check(rows):
    if [r["event"] for r in rows] != ["cold"] + ["reopen"] * 4:
        raise ValueError("缺少冷启动或完整的重开样本")
    if any(r["daemon"] != rows[0]["daemon"] for r in rows):
        raise ValueError("两次启动使用了不同的后台")
    if any(not 0 < r["time_ms"] <= 1000 for r in rows):
        raise ValueError("冷启动或重开超过 1 秒，保留全部时序")


def born(pid, exe):
    """The path and start time must both belong to this particular installation."""
    if pid <= 1:
        raise ValueError("异常进程号")
    lib = ctypes.CDLL("/usr/lib/libproc.dylib")
    path = ctypes.create_string_buffer(4096)
    # Darwin PROC_PIDTBSDINFO. The last two uint64 fields are seconds and microseconds.
    data = (ctypes.c_uint64 * 17)()
    if (lib.proc_pidpath(pid, path, len(path)) <= 0 or Path(os.fsdecode(path.value)).resolve() != exe
            or lib.proc_pidinfo(pid, 3, 0, ctypes.byref(data), 136) != 136):
        raise ValueError("系统进程路径或启动信息与专用安装不符")
    return data[15] + data[16] / 1e6


def startup(root, app):
    if (sys.platform != "darwin" or not os.environ.get("IWORK_TEST_FIXTURE")
            or any(os.environ.get(k) == "1" for k in ("IWORK_REOPEN_TEST", "IWORK_FAULT_TEST"))):
        raise ValueError("需要 macOS 和独立的季度报告样本，不与其它测试共用实例")
    os.environ["IWORK_PARALLEL_TEST"] = "1"
    spec, binary = stage(root, app)
    (root / "startup-check").touch(exist_ok=False)
    status = root / "data/run/daemon.status.json"
    lock = root / "data/run/daemon.lock"
    backend = binary / "iwork-daemon"
    server = None

    def identity():
        pid = int(json.loads(lock.read_bytes())["pid"])
        return pid, born(pid, backend)

    def record(event, **row):
        with (root / "startup.jsonl").open("a") as out:
            print(json.dumps(dict(event=event, daemon=server, **row)), file=out)

    try:
        # A single test bundle stays in the same installation for every launch, including the first.
        pids = set()
        for n in range(5):
            if server is not None and identity() != server:
                raise ValueError("后台进程已更换")
            before = time.time()
            with ThreadPoolExecutor(max_workers=1) as worker:
                window = worker.submit(exercise, root, spec, f"Launch{n}.xcresult")
                if not n:
                    deadline = time.monotonic() + 45
                    while not status.is_file() or json.loads(status.read_bytes())["phase"] != "Ready":
                        if window.done() or time.monotonic() > deadline:
                            window.result()
                            raise RuntimeError("未见应用自己拉起的后台")
                        time.sleep(0.002)
                    observed = time.time()
                    server = identity()
                window.result()
            after = time.time()
            proof = (root / "startup.result").rename(root / f"launch-{n}.json")
            (root / "startup.png").rename(root / f"launch-{n}.png")
            row = timing(json.loads(proof.read_bytes()))
            if (row["pid"] in pids or not before <= row["created"] < after
                    or identity() != server):
                raise ValueError("重开所用的进程或后台身份不符")
            pids.add(row["pid"])
            if n:
                record("reopen", n=n, **row)
            else:
                if not row["created"] <= server[1] <= observed:
                    raise ValueError("系统时钟与两个进程的启动顺序不符")
                record("cold", observed=observed, time_ms=(observed - server[1]) * 1000,
                       from_launch_ms=(observed - row["created"]) * 1000, client=row)
    finally:
        if lock.exists():
            current = identity()
            if server is not None and current != server:
                raise RuntimeError("测试后台身份发生变化，拒绝终止")
            os.kill(current[0], signal.SIGTERM)
            for _ in range(400):
                try:
                    os.kill(current[0], 0)
                except ProcessLookupError:
                    break
                time.sleep(0.025)
            else:
                raise TimeoutError("测试后台未在十秒内退出")

    rows = [json.loads(line) for line in (root / "startup.jsonl").read_text().splitlines()]
    print(json.dumps(rows))
    check(rows)


if __name__ == "__main__":
    startup(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(strict=True))
