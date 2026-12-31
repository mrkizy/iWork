"""A-1、A-2。在 Linux 隔离测试桌面模拟外部文件管理器和剪贴板，应用使用真实系统输入。"""

import hashlib
import subprocess
import time

import gi
import pyatspi as at

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, GdkPixbuf, GLib, Gtk

from linux_native import ROOT, click, confirm_host, find, focus, key, log, screenshot, wait

WORK = ROOT / "work"
LIMIT = 20 * 1024 * 1024


def drag(file):
    source = Gtk.Window()
    source.set_title("iWork file source")
    source.set_decorated(False)
    source.set_keep_above(True)
    source.set_default_size(160, 80)
    source.move(0, 0)
    handle = Gtk.Button(label="Drag")
    source.add(handle)
    handle.drag_source_set(
        Gdk.ModifierType.BUTTON1_MASK, [Gtk.TargetEntry.new("text/uri-list", 0, 0)], Gdk.DragAction.COPY
    )
    requests = []

    def content(_widget, _context, data, _info, _time):
        requests.append("text/uri-list")
        data.set_uris([file.as_uri()])

    handle.connect("drag-data-get", content)
    source.show_all()
    source.move(0, 0)
    # 分段移动，让 GTK 开始真实的 Xdnd 会话。界面上的放置位置是总入口输入框。
    process = subprocess.Popen(
        [
            "xdotool",
            "sleep",
            "0.6",
            "mousemove",
            "60",
            "42",
            "mousedown",
            "1",
            "sleep",
            "0.3",
            "mousemove",
            "100",
            "47",
            "sleep",
            "0.4",
            "mousemove",
            "150",
            "55",
            "sleep",
            "0.3",
            "mousemove",
            "600",
            "400",
            "sleep",
            "0.4",
            "mousemove",
            "745",
            "522",
            "sleep",
            "0.6",
            "mouseup",
            "1",
            "sleep",
            "0.8",
        ]
    )
    loop = GLib.MainLoop()

    def check():
        if process.poll() is None:
            return True
        loop.quit()
        return False

    GLib.timeout_add(100, check)
    loop.run()
    source.destroy()
    if process.returncode != 0 or not requests:
        screenshot("drag-failed")
        raise RuntimeError(f"文件拖动未交付 {file.name} {process.returncode}")
    log("drag", path=file.name, requests=requests)


def expect_file(name):
    return wait(
        lambda: at.findDescendant(
            at.Registry.getDesktop(0),
            lambda obj: obj.getRoleName() == "push button" and obj.name.startswith(name + " "),
        ),
        name,
        35,
    )


def check_file(file):
    node = expect_file(file.name)
    digest = hashlib.sha256(file.read_bytes()).hexdigest()
    stored = ROOT / "data/attachments/sha256" / digest[:2] / digest
    if stored.read_bytes() != file.read_bytes():
        raise ValueError(file.name)
    log("verified", display=node.name, size=file.stat().st_size, sha256=digest)


def choose(file):
    click("添加附件")
    wait(lambda: focus() == "Open File", "文件选择窗口")
    key("key", "ctrl+l")
    # GTK 对话框出现后，路径输入框可能还没获得焦点，直接打字会漏掉开头的斜杠。
    entry = wait(
        lambda: at.findDescendant(
            at.Registry.getDesktop(0),
            lambda o: o.getRoleName() == "text" and o.getState().contains(at.STATE_FOCUSED),
        ),
        "路径输入框",
    )
    key("key", "ctrl+a")
    key("type", "--delay", "19", str(file))
    wait(lambda: entry.queryText().getText(0, -1) == str(file), "选择路径不符")
    time.sleep(0.55)
    screenshot("picker-" + file.stem)
    key("key", "Return")
    time.sleep(0.65)
    if focus() == "Open File":
        key("key", "Return")
    wait(lambda: focus() == "iWork", "关闭文件选择窗口")
    log("choose", file=file.name)


def dragged_file():
    sample = WORK / "dropped 资料.dat"
    sample.write_bytes(b"DND native file 95701\x00")
    drag(sample)
    check_file(sample)
    screenshot("dropped-file")


def folder():
    sample = WORK / "Demo drop"
    sample.mkdir()
    (sample / "doc.txt").write_text("A-1 真实拖入目录")
    drag(sample)
    entry = wait(lambda: find("目录路径", "entry"), "添加项目")
    value = entry.queryText().getText(0, -1)
    if value != str(sample):
        raise ValueError(f"目录路径不一致 {value}")
    screenshot("dropped-folder")
    log("project path", folder=sample.name)
    click("添加")
    wait(lambda: find("初始化并添加"), "没有初始化提示")
    screenshot("folder-init")
    click("初始化并添加")
    wait(lambda: find(sample.name), "未创建项目", 35)
    if not (sample / ".git").is_dir():
        raise ValueError("仓库没有被初始化")
    result = subprocess.check_output(["git", "-C", sample, "show", "HEAD:doc.txt"])
    if result != (sample / "doc.txt").read_bytes():
        raise ValueError("首次提交内容与原文件不同")
    screenshot("folder-added")
    log("initialized", file="doc.txt", folder=sample.name)


def paste(mime, content):
    # xclip 只服务当前专用 Xvfb，不借用或覆盖真实桌面剪贴板。
    owner = subprocess.Popen(
        ["xclip", "-selection", "clipboard", "-t", mime, "-i", "-quiet", str(content)],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        time.sleep(0.6)
        data = subprocess.check_output(["xclip", "-selection", "clipboard", "-t", mime, "-o"], timeout=4)
        if data != content.read_bytes():
            raise RuntimeError("测试剪贴板交接不完整")
        target = find("说出想法", "entry")
        if focus() != "iWork" or not target.queryComponent().grabFocus():
            raise RuntimeError("输入框没有焦点")
        key("key", "ctrl+v")
        time.sleep(1)
        log("paste", format=mime, size=len(data))
    finally:
        owner.terminate()
        owner.wait(timeout=4)


def clipboard():
    image = WORK / "card-579.png"
    data = GdkPixbuf.Pixbuf.new(GdkPixbuf.Colorspace.RGB, True, 8, 48, 21)
    data.fill(0xC98722FF)
    data.savev(str(image), "png", [], [])
    paste("image/png", image)
    generated = WORK / "粘贴图片.png"
    generated.write_bytes(image.read_bytes())
    check_file(generated)
    screenshot("pasted-image")

    source = WORK / "有空格的 图片.png"
    source.write_bytes(image.read_bytes())
    uri = WORK / "uris.txt"
    uri.write_bytes((source.as_uri() + "\r\n").encode())
    paste("text/uri-list", uri)
    check_file(source)
    screenshot("pasted-file")

    plain = WORK / "plain.txt"
    plain.write_text("TXT-Clipboard-901")
    paste("UTF8_STRING", plain)
    text = find("说出想法", "entry").queryText().getText(0, -1)
    if text != plain.read_text():
        raise ValueError("未保留普通文字粘贴，或夹杂了文件路径")
    log("text", value=text)
    screenshot("pasted-text")


def bounds():
    def has_size_error(o):
        expected = "单个附件不能超过 20 MB"
        if expected in (o.name or ""):
            return True
        if o.getRoleName() != "section":
            return False
        try:
            return expected in o.queryText().getText(0, -1)
        except NotImplementedError:
            return False

    for n in [LIMIT, LIMIT + 1]:
        path = WORK / f"size-{n}.dat"
        with path.open("wb") as stream:
            stream.truncate(n)
        choose(path)
        if n == LIMIT:
            check_file(path)
            screenshot("size-ok")
        else:
            wait(
                lambda: at.findDescendant(at.Registry.getDesktop(0), has_size_error),
                "没有超限提示",
            )
            screenshot("size-over")
            if find(path.name + " 20.0 MB") or any(
                t.stat().st_size > LIMIT for t in (ROOT / "data/attachments/sha256").glob("*/*")
            ):
                raise ValueError("超限附件未被拒绝")
            log("rejected", size=n)


def run():
    confirm_host()
    if focus() != "iWork" or not (WORK / "iwork-acceptance.md").is_file():
        raise RuntimeError("需在 linux_native.py 成功后运行")
    click("总入口")
    wait(lambda: find("说出想法", "entry"), "输入")
    if find("移除附件"):
        raise ValueError("需使用空输入框")
    sample = WORK / "picked-581.txt"
    sample.write_text("Native file UTF-8 界面核对 581\n")
    choose(sample)
    check_file(sample)
    dragged_file()
    bounds()
    clipboard()
    folder()


if __name__ == "__main__":
    try:
        run()
    except Exception:
        screenshot("files-error")
        raise
