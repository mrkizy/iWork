"""用系统无障碍接口和真实 X11 键盘操作测试副本，不接触 WebView 或数据库。"""

import hashlib
import json
import os
import subprocess
import sys
import time
from pathlib import Path

import gi
import pyatspi as at

gi.require_version("Gdk", "3.0")

ROOT = Path(sys.argv[1]).resolve(strict=True)


def confirm_host():
    pid = int((ROOT / "client.pid").read_text())
    exe = Path(f"/proc/{pid}/exe").resolve(strict=True)
    if pid <= 1 or exe not in (ROOT / "iwork/iwork-client", Path("/opt/iwork/iwork-client")):
        raise ValueError("测试客户端不匹配")
    if (ROOT / "test.so").exists():
        raise ValueError("原生测试必须使用 --native 启动")
    if (
        ROOT.stat().st_uid != os.getuid()
        or ROOT.stat().st_mode & 0o077
        or f"export DISPLAY={os.environ['DISPLAY']}\n" not in (ROOT / "display").read_text()
    ):
        raise ValueError("仅允许专用测试账号和独立桌面")
    if not (ROOT / "data/backups").is_dir():
        raise ValueError("只测试由旧版合成样本升级的宿主")
    return pid


def key(*cmd):
    result = subprocess.run(["xdotool", *cmd], capture_output=True, text=True)
    # 对话框出现、切换焦点的瞬间 X11 可能没有活动窗口，交给 wait 等待切换完成。
    if cmd[0] == "getactivewindow" and result.returncode == 1:
        return ""
    result.check_returncode()
    return result.stdout.strip()


def log(action, **fields):
    print(json.dumps(dict(time=time.time(), action=action, **fields), ensure_ascii=False), flush=True)


def wait(fn, reason, seconds=15):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        value = fn()
        if value:
            return value
        time.sleep(0.15)
    raise TimeoutError(reason)


def screenshot(name):
    from gi.repository import Gdk

    screen = Gdk.get_default_root_window()
    picture = Gdk.pixbuf_get_from_window(screen, 0, 0, screen.get_width(), screen.get_height())
    picture.savev(str(ROOT / f"{name}.png"), "png", [], [])


def find(name, role="push button"):
    return at.findDescendant(
        at.Registry.getDesktop(0), lambda node: node.name == name and node.getRoleName() == role
    )


def click(name):
    node = wait(lambda: find(name), name)
    if not node.queryAction().doAction(0):
        raise RuntimeError(name)
    log("click", name=name)


def focus():
    return key("getactivewindow", "getwindowname")


def run():
    pid = confirm_host()
    wait(lambda: find("MigrationLab"), "没有迁入合成样本")
    wait(lambda: find("收件箱 1"), "没有唯一一封续接信")
    wait(lambda: focus() == "(1) iWork", "窗口标题未显示一封待答复信")
    log("before", title=focus(), pending=1)
    click("任务树")
    wait(lambda: find("新对话"), "没有任务树节点")
    # 独立终端只运行 sleep，不接受或执行测试内容。
    other = subprocess.Popen(
        ["xterm", "-title", "iWork-Shortcut-Control", "-geometry", "80x23+225+200", "-e", "sleep", "120"],
        cwd=ROOT / "work",
        stderr=subprocess.DEVNULL,
    )
    try:
        wait(lambda: focus() == "iWork-Shortcut-Control", "未切到其他应用")
        screenshot("shortcut-before")
        log("outside", title=focus())
        key("key", "ctrl+shift+space")
        wait(lambda: key("getactivewindow", "getwindowpid") == str(pid), "没有激活 iWork")
        entry = wait(lambda: find("说出想法", "entry"), "未显示总入口")
        marker = "O8-CROSS-APP-629"
        key("type", "--delay", "35", marker)
        value = entry.queryText()
        wait(lambda: value.getText(0, -1) == marker, "未聚焦总入口输入框")
        log("shortcut", title=focus(), text=value.getText(0, -1))
        screenshot("shortcut-after")
        key("key", "ctrl+a", "BackSpace")
    finally:
        if other.poll() is None:
            other.terminate()
        other.wait(timeout=10)
    click("任务树")
    click("新对话")
    click("导出")
    wait(lambda: focus() == "Save File", "没有原生保存窗口")
    screenshot("native-export")
    name = "iwork-acceptance.md"
    path = ROOT / "work" / name
    if path.exists():
        raise ValueError("请在新宿主上运行")
    key("key", "ctrl+a")
    key("type", name)
    key("key", "Return")
    wait(lambda: path.is_file() and path.stat().st_size > 20, "未生成文件")
    body = path.read_text()
    if (
        "## 执行记录" not in body
        or body.count("DONE-63451") != 3
        or "PRIVATE-" in body
        or "MIGRATED-81342" in body
    ):
        raise ValueError("记录丢失或包含其他任务")
    log("export", bytes=path.stat().st_size, sha256=hashlib.sha256(path.read_bytes()).hexdigest())
    click("收件箱 1")
    click("放弃")
    wait(lambda: find("收件箱"), "待答复数未归零")
    wait(lambda: focus() == "iWork", "清除角标后标题未恢复")
    log("after", title=focus(), pending=0)
    screenshot("badge-cleared")


if __name__ == "__main__":
    run()
