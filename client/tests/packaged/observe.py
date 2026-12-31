"""每 30 秒从独立终端记录宿主、后台与 WebKit 的存活情况。不会请求或改变业务状态。"""
import csv
import datetime
import json
import subprocess
import sys
import time
from pathlib import Path


def sample(root, pid):
    try:
        fields = subprocess.check_output(
            ["ps", "-p", str(pid), "-o", "pid=,rss=,%cpu=,etime=,state=,comm="],
            timeout=6, text=True, stderr=subprocess.DEVNULL,
        ).strip().split(maxsplit=5)
    except subprocess.TimeoutExpired:
        return [pid, 0, 0, "-", "timeout"]
    except subprocess.CalledProcessError:
        fields = []
    if len(fields) != 6 or root not in Path(fields[-1]).resolve().parents:
        return [0, 0, 0, "-", "gone"]
    return fields[:5]


def size(path):
    try:
        return path.stat().st_size
    except FileNotFoundError:
        return 0


def observe(run, minutes):
    desktop = int((run / "client.pid").read_text())
    lock = run / "data/run/daemon.lock"
    daemon = json.loads(lock.read_text())["pid"]
    clock = time.monotonic()
    with (run / "uptime.csv").open("x", buffering=1) as out:
        writer = csv.writer(out, lineterminator="\n")
        writer.writerow(["UTC", "elapsed_s", "app", "app_KiB", "app_cpu", "app_etime", "app_state",
                         "daemon", "daemon_KiB", "daemon_cpu", "daemon_etime", "daemon_state",
                         "window", "window_sample_age_ms", "db_bytes", "wal_bytes"])
        while True:
            start = time.monotonic()
            client = sample(run, desktop)
            server = sample(run, daemon)
            heartbeat = json.loads((run / "heartbeat.json").read_text())
            age = round((time.time() - heartbeat["time"]) * 1000)
            status = "timeout" if age > 45000 else "connected" if heartbeat["connected"] else "unknown"
            elapsed = time.monotonic() - clock
            writer.writerow([datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="seconds"),
                             round(elapsed, 1), *client, *server, status, age,
                             size(run / "data/iwork.db"), size(run / "data/iwork.db-wal")])
            if client[-1] == "gone" or server[-1] == "gone":
                raise SystemExit(2)
            if elapsed >= minutes * 60:
                return
            time.sleep(max(0, 30 - (time.monotonic() - start)))


if __name__ == "__main__":
    observe(Path(sys.argv[1]).resolve(), int(sys.argv[2]) if len(sys.argv) > 2 else 510)
