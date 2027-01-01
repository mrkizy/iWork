"""Match a complete public response to the one connection that produced it. Synthetic test hosts only."""
from collections import defaultdict
from contextlib import closing
import json
from pathlib import Path
import sqlite3
import sys

from frames import quantiles


def streams(lines):
    by_connection = defaultdict(list)
    for line in lines:
        row = json.loads(line)
        if row["target"] != "iwork_agent_acp::latency":
            continue
        fields = row["fields"]
        if set(fields) != {"bytes", "received_us", "connection", "message"}:
            raise ValueError("片段计时日志字段不符")
        when, length = fields["received_us"], fields["bytes"]
        packets = by_connection[fields["connection"]]
        if when <= 0 or length <= 0 or (packets and packets[-1][0] > when):
            raise ValueError("接收记录长度或时钟异常")
        packets.append((when, length))
    return by_connection


def bind(records, by_connection):
    # An event may be committed much later than receipt. Use its timestamp solely
    # as an upper bound. Require every UTF-8 byte and every message boundary.
    def fits(packets):
        index = 0
        for _, created, committed, text in records:
            if not text or index == len(packets) or packets[index][0] >= (created + 1) * 1000:
                return False
            remaining = len(text)
            while remaining > 0 and index < len(packets):
                at, length = packets[index]
                if at >= (committed + 1) * 1000:
                    return False
                remaining -= length
                index += 1
            if remaining:
                return False
        return index == len(packets)

    candidates = [key for key, packets in by_connection.items() if fits(packets)]
    if len(candidates) != 1:
        raise ValueError(f"要求单回合完整匹配，实际有 {len(candidates)} 个候选连接")
    return candidates[0]


def summary(records, by_connection, start, end):
    initial, trace = start["metrics"], end["metrics"]
    markers = initial["markers"]
    if (not start.get("visible") or not end.get("visible") or not records
            or initial["start"] != trace["start"] or trace["markers"] != markers or not markers
            or trace["hidden"] or trace["interrupted"] or trace["unseen"]
            or len(set(markers)) != len(markers)
            or sorted(markers) != sorted(row["marker"] for row in trace["frames"])):
        raise ValueError("标记遗漏、重复、不可见或窗口切换")
    selected = bind(records, by_connection)
    packets = by_connection[selected]

    def timestamp(offset):
        for i, (at, size) in enumerate(packets):
            if offset < size:
                return i, at
            offset -= size
        raise ValueError("片段不完整")

    data = []
    for frame in trace["frames"]:
        added, first, painted = (frame[k] for k in ("added", "first", "painted"))
        if (not trace["start"] <= added <= first <= painted <= trace["end"]
                or not frame["rects"] or not frame["next"]):
            raise ValueError("文字范围或绘制时间无效")
        marker = frame["marker"].encode()
        hits = []
        base = 0
        for seq, _, _, text in records:
            if text.count(marker) == 1:
                hits.append((seq, base + text.index(marker)))
            elif marker in text:
                raise ValueError("同一标记出现在多处")
            base += len(text)
        if len(hits) != 1:
            raise ValueError("历史记录无法唯一定位本条消息")
        seq, offset = hits[0]
        begin, received_first = timestamp(offset)
        last, received_full = timestamp(offset + len(marker) - 1)
        if received_first < trace["start"] * 1000 or received_full >= (added + 1) * 1000:
            raise ValueError("接收时间不在本次观察时间范围")
        # WebKit Date.now has integer millisecond resolution. Include the entire last millisecond.
        data.append(dict(marker=frame["marker"], seq=seq, first_packet=begin, last_packet=last,
                         first_us=received_first, full_us=received_full, added_ms=added, visible_ms=painted,
                         first_to_visible_ms=painted + 1 - received_first / 1000,
                         complete_to_visible_ms=painted + 1 - received_full / 1000))
    return dict(connection=selected, frames=len(packets), bytes=sum(size for _, size in packets),
                samples=data, first_to_visible_ms=quantiles([s["first_to_visible_ms"] for s in data]),
                complete_to_visible_ms=quantiles([s["complete_to_visible_ms"] for s in data]))


def measure(root, task, start, end):
    if not (root / "Desktop.xctestrun").is_file() or not (root / "hashes.json").is_file():
        raise ValueError("仅能分析专用托管应用副本")
    db = (root / "data/iwork.db").resolve(strict=True)
    with closing(sqlite3.connect(db.as_uri() + "?mode=ro", uri=True)) as conn:
        records = []
        for seq, raw, committed in conn.execute(
                "SELECT r.seq, r.data, e.at FROM ade_records r JOIN events e ON e.seq=r.seq "
                "WHERE r.task=? ORDER BY r.seq", (task,)):
            msg = json.loads(raw)["message"]
            if msg["role"] == "agent":
                records.append((seq, msg["at"], committed, msg["text"].encode()))
    with (root / "data/logs/daemon.log").open() as log:
        return summary(records, streams(log), start, end)


if __name__ == "__main__":
    host, key, begin, finish = sys.argv[1:]
    root = Path(host).resolve(strict=True)
    def read(index):
        return json.loads((root / "steps" / f"{int(index):05d}.result").read_bytes())
    print(json.dumps(measure(root, key, read(begin), read(finish)), ensure_ascii=False))
