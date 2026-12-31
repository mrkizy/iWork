"""按测试实例的进程树计量 ADE 负载。仅采集程序短名、内存、CPU、任务状态及序号。"""

import argparse
import json
import os
import sqlite3
import subprocess
import sys
import time
from collections import Counter, defaultdict
from datetime import datetime, timezone
from pathlib import Path


def processes():
    executable = "ucomm=" if sys.platform == "darwin" else "comm="
    output = subprocess.check_output(
        ["ps", "-A", "-o", "pid=,ppid=,rss=,%cpu=," + executable], text=True, timeout=10
    )
    result = {}
    for line in output.splitlines():
        parts = line.split(None, 4)
        if len(parts) != 5:
            continue
        pid, parent, rss, cpu, name = parts
        result[int(pid)] = dict(
            pid=int(pid), parent=int(parent), kib=int(rss), cpu=float(cpu), name=name.strip()
        )
    return result


def tree(procs, desktop, server):
    children = defaultdict(list)
    for row in procs.values():
        children[row["parent"]].append(row["pid"])
    visited = set()

    def descend(pid, group):
        if pid in visited or pid not in procs:
            return
        visited.add(pid)
        row = procs[pid]
        yield dict(row, group=group)
        for child in children[pid]:
            if child == server:
                continue
            sub = group
            if group == "daemon":
                sub = {"node": "adapter", "claude": "probe", "codex": "probe"}.get(
                    procs[child]["name"], "other"
                )
            elif group == "adapter":
                sub = "vendor"
            yield from descend(child, sub)

    return list(descend(server, "daemon")) + list(descend(desktop, "client"))


def sample(root, db):
    client = int((root / "client.pid").read_text())
    server = json.loads((root / "data/run/daemon.lock").read_text())["pid"]
    rows = tree(processes(), client, server)
    if not {client, server} <= {r["pid"] for r in rows}:
        raise RuntimeError("宿主或服务进程不存在")
    groups = defaultdict(Counter)
    names = Counter()
    for row in rows:
        g = groups[row["group"]]
        g.update(count=1, kib=row["kib"], cpu=row["cpu"])
        names[row["name"]] += 1
    # 只读快照与系统进程表不是同一个时间点，保留原始样本，不能把排队或检查计为在跑的厂商。
    db.execute("BEGIN")
    try:
        (head,) = db.execute("SELECT COALESCE(MAX(seq),0) FROM events").fetchone()
        state = Counter(
            status for (status,) in db.execute("SELECT json_extract(value,'$.status') FROM ade_tasks")
        )
        running = [
            row[0]
            for row in db.execute("""SELECT id FROM ade_tasks
                 WHERE json_extract(value,'$.status')='active'
                   AND coalesce(json_extract(value,'$.attempt'),'')<>''
                   AND coalesce(json_extract(value,'$.form'),'')='' ORDER BY id""")
        ]
    finally:
        db.rollback()
    return dict(
        ts=datetime.now(timezone.utc).isoformat(timespec="milliseconds"),
        head=head,
        states=state,
        active=running,
        groups=groups,
        names=names,
        load=os.getloadavg(),
        processes=rows,
    )


def record(root, label, seconds, interval):
    path = root / "data/iwork.db"
    if not path.is_file() or not (root / "steps").is_dir() or not (root / "hashes.json").is_file():
        raise ValueError("只采集独立的打包应用测试")
    start = time.monotonic()
    with (
        sqlite3.connect(path.as_uri() + "?mode=ro", uri=True) as db,
        (root / (label + ".jsonl")).open("x", buffering=1) as out,
    ):
        while time.monotonic() - start < seconds and not (root / (label + ".stop")).exists():
            sample_start = time.monotonic()
            data = sample(root, db)
            print(
                json.dumps(
                    dict(
                        elapsed=round(sample_start - start, 3),
                        cost=round(time.monotonic() - sample_start, 3),
                        **data,
                    )
                ),
                file=out,
            )
            time.sleep(max(0, interval - (time.monotonic() - sample_start)))


def summary(path):
    samples = [json.loads(line) for line in path.read_text().splitlines()]

    def concurrent(row):
        agents = {p["pid"] for p in row["processes"] if p["group"] == "adapter"}
        attached = {
            p["parent"] for p in row["processes"] if p["group"] == "vendor" and p["name"] == "codex"
        }
        return min(len(agents & attached), len(row["active"]))

    peak = max(samples, key=concurrent)
    parallel = concurrent(peak)
    queued = [
        r for r in samples if parallel and concurrent(r) == parallel and r["states"].get("queued", 0)
    ]
    result = dict(
        samples=len(samples),
        start=samples[0]["ts"],
        end=samples[-1]["ts"],
        max_active=max(len(r["active"]) for r in samples),
        max_overlapping=parallel,
        queued_samples=len(queued),
        first_queued=queued[0]["ts"] if queued else None,
        last_queued=queued[-1]["ts"] if queued else None,
        peak_load_1m=max(r["load"][0] for r in samples),
        peak_utc=peak["ts"],
        peak_names=peak["names"],
        peak_groups=peak["groups"],
        max_rss_kib={},
        sample_gaps_s=max((y["elapsed"] - x["elapsed"] for x, y in zip(samples, samples[1:])), default=0),
    )
    for group in ["daemon", "client", "adapter", "vendor", "other", "probe"]:
        result["max_rss_kib"][group] = max(r["groups"].get(group, {}).get("kib", 0) for r in samples)
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("root", type=Path)
    parser.add_argument("label")
    parser.add_argument("--summary", action="store_true")
    parser.add_argument("--seconds", type=float, default=900)
    parser.add_argument("--interval", type=float, default=0.8)
    args = parser.parse_args()
    root = args.root.resolve(strict=True)
    if not args.label.isidentifier():
        parser.error("采样名称应为标识符")
    if args.summary:
        summary(root / (args.label + ".jsonl"))
    else:
        record(root, args.label, args.seconds, args.interval)
