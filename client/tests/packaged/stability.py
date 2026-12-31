"""从 30 秒连续采样、只读事件表及独立 Git 仓库核对长时运行。不给产品作最终验收判定。"""

import argparse
import csv
import hashlib
import json
import re
import sqlite3
import statistics
import subprocess
from collections import Counter
from contextlib import closing
from pathlib import Path


def process(samples, prefix):
    rss = [int(row[prefix + "_KiB"]) for row in samples]
    tail = [float(row[prefix + "_cpu"]) for row in samples[-20:]]
    ids = sorted({row[prefix] for row in samples})
    states = Counter(row[prefix + "_state"] for row in samples)
    initial = statistics.median(rss[:20])
    final = statistics.median(rss[-20:])
    return dict(
        pids=ids,
        states=states,
        first_kib=rss[0],
        last_kib=rss[-1],
        peak_kib=max(rss),
        first_20_median_kib=initial,
        last_20_median_kib=final,
        end_to_start_percent=round(100 * (rss[-1] / rss[0] - 1), 3) if rss[0] else None,
        median_growth_percent=round(100 * (final / initial - 1), 3) if initial else None,
        last_20_cpu_mean=round(statistics.mean(tail), 3),
    )


def events(db):
    dig = hashlib.sha256()
    last = 0
    for row in db.execute(
        "SELECT seq,stream_kind,stream_id,type,payload,command_id,actor,at FROM events ORDER BY seq"
    ):
        seq = row[0]
        if seq != last + 1:
            raise ValueError(f"事件缺口 {last} → {seq}")
        last = seq
        for item in row:
            val = item if isinstance(item, bytes) else json.dumps(item, ensure_ascii=False).encode()
            dig.update(len(val).to_bytes(8, "big"))
            dig.update(val)
    return dict(head=last, sha256=dig.hexdigest())


def project_evidence(db, project):
    # 项目位置由命令行明确给出。数据库里其他项目的目录不用于 Git 命令。
    def git(*args):
        return subprocess.check_output(["git", "-C", project, *args], text=True).strip()

    head = git("rev-parse", "HEAD")
    rows = db.execute("""SELECT t.value,d.value,p.value FROM ade_tasks t
            JOIN ade_deliveries d ON d.id=json_extract(t.value,'$.delivery')
            JOIN ade_projection p ON p.id=json_extract(t.value,'$.project') AND p.collection='projects'
            WHERE json_extract(t.value,'$.status')='completed' AND json_extract(t.value,'$.write_code')
            AND json_extract(t.value,'$.workspace.merged') ORDER BY t.id""")
    result = []
    for raw in rows:
        task, delivery, config = map(json.loads, raw)
        if config["path"] != str(project):
            continue
        rev = delivery["revision"]
        if not re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}", rev) or delivery["task"] != task["id"]:
            raise ValueError("交付与任务不对应或版本编号无效")
        git("merge-base", "--is-ancestor", rev, head)
        files = git("diff-tree", "--no-commit-id", "-r", "--name-only", rev + "^", rev).splitlines()
        result.append(
            dict(
                task=task["id"],
                root=task["root"],
                depth=task["depth"],
                title=task["title"],
                revision=rev,
                outcome=delivery["outcome"],
                files=files,
                checks_sha256=hashlib.sha256(delivery["checks"].encode()).hexdigest(),
            )
        )
    return dict(project=project.name, head=head, merged=len(result), deliveries=result)


def collect(root, project, closed):
    if not (root / "hashes.json").is_file() or not (root / "steps").is_dir():
        raise ValueError("需要专用的独立测试目录")
    with (root / "uptime.csv").open(newline="") as f:
        rows = list(csv.DictReader(f))
    if len(rows) < 2 or any(None in r.values() for r in rows):
        raise ValueError("采样为空或仍在追加行")
    times = [float(row["elapsed_s"]) for row in rows]
    gaps = [b - a for a, b in zip(times, times[1:])]
    dbfile = root / "data/iwork.db"
    if closed and ((root / "data/iwork.db-wal").exists() or (root / "data/iwork.db-shm").exists()):
        raise ValueError("检查点未关闭，不能使用静态读模式")
    uri = dbfile.as_uri() + ("?immutable=1" if closed else "?mode=ro")
    with closing(sqlite3.connect(uri, uri=True)) as db:
        db.execute("PRAGMA query_only=1")
        db.execute("BEGIN")
        integrity = db.execute("PRAGMA quick_check").fetchall()
        if integrity != [("ok",)] or db.execute("PRAGMA foreign_key_check").fetchone():
            raise ValueError("数据库一致性校验失败")
        stream = events(db)
        landed = project_evidence(db, project)
        statuses = dict(
            db.execute("SELECT json_extract(value,'$.status'),count(*) FROM ade_tasks GROUP BY 1")
        )
        letters = db.execute("SELECT count(*) FROM ade_letters").fetchone()[0]
    return dict(
        commit=(root / "commit").read_text().strip(),
        binaries=json.loads((root / "hashes.json").read_text()),
        start=rows[0]["UTC"],
        end=rows[-1]["UTC"],
        sample_span_seconds=round(times[-1] - times[0], 1),
        samples=len(rows),
        max_gap_seconds=round(max(gaps), 1),
        min_gap_seconds=round(min(gaps), 1),
        client=process(rows, "app"),
        daemon=process(rows, "daemon"),
        window=Counter(row["window"] for row in rows),
        oldest_heartbeat_ms=max(int(r["window_sample_age_ms"]) for r in rows),
        events=stream,
        statuses=statuses,
        letters=letters,
        integrity="ok",
        evidence=landed,
    )


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("root", type=Path)
    args.add_argument("project", type=Path)
    args.add_argument("--closed", action="store_true", help="仅对确认已停机的测试库使用")
    opts = args.parse_args()
    data = collect(opts.root.resolve(strict=True), opts.project.resolve(strict=True), opts.closed)
    print(json.dumps(data, ensure_ascii=False, indent=2))
