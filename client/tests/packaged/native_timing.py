"""校验隔离 macOS 窗口的受信按键与局部快照。缺少任一证据不得参与计时。"""
import base64
import json
import math
import sys
from pathlib import Path

from frames import quantiles


def pixels(row, size):
    p = row["pixels"]
    data = base64.b64decode(p["gray"], validate=True)
    if size != (p["width"], p["height"]) or len(data) != size[0] * size[1]:
        raise ValueError("快照尺寸或像素字节数不一致")
    return data


def glyph(one, two, width):
    """插入 m 应改变多个字形列。忽略光标亮灭会引起的窄条差异。"""
    index = [i for i, (a, b) in enumerate(zip(one, two)) if abs(a - b) >= 32]
    if (len({i % width for i in index}) < 6 or len({i // width for i in index}) < 5
            or len(index) < 25):
        raise ValueError("像素变化不足以确认输入字符")
    return index


def summary(result):
    display = result.get("display", {})
    if (not isinstance(display, dict) or not all(display.get(k, 0) > 0 for k in ("id", "width", "height"))
            or display.get("asleep") is not False or not all(display.get(k) is True for k in (
                "online", "active", "keyWindow", "appActive", "windowVisible", "viewportOnScreen"))):
        raise ValueError("测试窗口失焦、屏幕不可用或视口未完整显示")
    m = result["metrics"]
    n, rows = m["count"], m["rows"]
    if (result.get("visible") is not True or not 2 <= n <= 240 or n % 2
            or len(rows) != n + 2 or m["label"] not in ("说出想法", "插话")):
        raise ValueError("不可见、输入框不符或样本不完整")
    size = tuple(rows[0]["pixels"][k] for k in ("width", "height"))
    one, two = (pixels(r, size) for r in rows[:2])
    changed = glyph(one, two, size[0])
    elapsed = []
    prior = 0
    for i, row in enumerate(rows):
        event = row["event"]
        value = "" if i == n + 1 else ("mm" if i % 2 else "m")
        key = "m" if i == 0 or value == "mm" else "delete"
        if (row["index"] != i or row["key"] != key or row["value"] != value
                or event["received"] != i + 1 or event["length"] != len(value)
                or event["type"] != ("insertText" if key == "m" else "deleteContentBackward")
                or row["window"] is not True or not all(event.get(k) is True for k in (
                    "trusted", "focused", "focusedNow", "expected", "ok", "visible",
                    "visibleNow", "stillVisible"))):
            raise ValueError(f"窗口、事件或按键不符，序号 {i}")
        dt = (row["end"] - row["start"]) * 1000
        if (not math.isfinite(dt) or not prior <= row["start"] < row["end"]
                or not math.isclose(row["elapsedMs"], dt, abs_tol=0.001)
                or not math.isclose((row["captured"] - row["epoch"]) * 1000, dt, abs_tol=3)
                or not row["epoch"] * 1000 - 3 <= event["at"] <= event["frameAt"]
                <= row["captured"] * 1000 + 3):
            raise ValueError(f"按键与绘制时钟不一致，序号 {i}")
        prior = row["end"]
        image = pixels(row, size)
        if value:
            # 与本轮同一位置的两个已知快照比对。只比较显示字符后真正变化的部分。
            target, other = (one, two) if value == "m" else (two, one)
            distance = sum(abs(target[j] - image[j]) for j in changed)
            alternative = sum(abs(other[j] - image[j]) for j in changed)
            if distance >= alternative:
                raise ValueError(f"快照与预期字形不一致，序号 {i}")
        elapsed.append(dt)

    return dict(
        samples=quantiles(elapsed[1:-1]), all_keys=quantiles(elapsed),
        inserted=quantiles(elapsed[1:-1:2]), removed=quantiles(elapsed[2:-1:2]),
        step=result["step"], label=m["label"], epochs=[rows[0]["epoch"], rows[-1]["captured"]],
        pixels_changed=len(changed), area=m["area"], display=display, unit="ms",
    )


if __name__ == "__main__":
    for item in sys.argv[1:]:
        print(json.dumps(summary(json.loads(Path(item).read_bytes())), ensure_ascii=False))
