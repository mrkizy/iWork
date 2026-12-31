"""macOS 打包版的原生问卷中断、实时插话和连续总入口查询回归（R-6、I-3、T-13、O-5、O-7）。"""

import argparse
import subprocess
import time
from pathlib import Path

from load import ready
from run import crash, fault_daemon, step

QUESTION = "回到未回答的问题"
ORDER = "验证插话先后顺序"


def wait_for(description, probe, seconds=120):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        value = probe()
        if value:
            return value
        time.sleep(0.65)
    raise TimeoutError(description)


class Desktop:
    def __init__(self, root, *, reopen=False):
        if (
            not (root / "hashes.json").is_file()
            or not (root / "heartbeat.json").is_file()
            or not ((root / "allow-reopen-test").is_file() if reopen else fault_daemon(root))
        ):
            raise ValueError("仅支持启用对应测试的独立运行中宿主")
        self.root = root
        self.work = root / "work"
        self.project = self.work / "ArcLab"
        self.trees = self.work / "worktrees"
        if self.project.exists() or self.trees.exists() and any(self.trees.iterdir()):
            raise ValueError("需要全新测试目录")

    def act(self, op, **opts):
        result = step(self.root, op, **opts)
        if op != "dump":
            print(result["step"], op, opts.get("name", ""), flush=True)
        return result.get("page", {})

    def click(self, name, **opts):
        self.act("click", name=name, **opts)

    def fill(self, name, text):
        self.act("fill", name=name, value=text)

    def wait(self, *words):
        def read():
            text = self.act("dump")["text"]
            return text if all(x in text for x in words) else None

        return wait_for(f"窗口未显示 {words}", read)

    def save(self, name):
        page = self.act("dump")
        (self.root / (name + ".txt")).write_text(page["text"])
        self.act("shot")
        return page["text"]

    def create(self, title, goal):
        self.click("任务树")
        ready(self.root, "新建任务")
        self.click("新建任务", n=1)
        options = [
            e for e in self.act("dump")["controls"] if e["tag"] == "select" and e["name"] == "项目"
        ]
        val = next(x[1] for x in options[-1]["options"] if x[0] == self.project.name)
        if options[-1]["value"] != val:
            self.act("select", name="项目", n=len(options), tag="select", value=val)
        self.fill("任务标题", title)
        self.fill("任务目标", goal)
        self.click("创建任务")
        ready(self.root, title)

    def accept(self, key):
        receipts = list(self.trees.glob(f"*/*/{key}.receipt"))
        assert len(receipts) == 1 and receipts[0].read_text() == key + " OK", receipts
        self.click("通过并合入")
        receipt = self.project / (key + ".receipt")
        wait_for("未合入 " + key, receipt.is_file)
        assert receipt.read_text() == key + " OK"
        print("MERGED", receipt)
        self.save("landed-" + key)


def prepare(ui):
    p = ui.project
    p.mkdir()

    def git(*args):
        subprocess.run(["git", "-C", p, *args], check=True)

    git("init", "-b", "main")
    git("config", "user.name", "Recovery Test")
    git("config", "user.email", "recovery@example.invalid")
    (p / "probe.py").write_text("""from pathlib import Path
import time,sys
if __name__=="__main__":
    marker=Path(sys.argv[1]+".receipt")
    with marker.open("x") as f: f.write(sys.argv[1]+" OK")
    print("RECEIPT "+marker.read_text(), flush=True)
    time.sleep(int(sys.argv[2]))
""")
    git("add", "probe.py")
    git("commit", "-m", "Record an isolated probe with a unique marker per call")
    ui.click("设置")
    vendor = ready(ui.root, "厂商", "select")
    if vendor["value"] != "codex":
        ui.act("select", name="厂商", value="codex")
        ui.click("保存设置")
        time.sleep(1)
    ui.click("项目")
    ui.click("添加项目", n=1)
    ui.fill("目录路径", str(p))
    ui.click("添加")
    ready(ui.root, str(p))


def recover_question(ui):
    ui.create(
        QUESTION,
        "这是隔离仓库的集成测试，目标是验证原厂问卷能否在中断后恢复，不涉及任何项目决策。请直接调用一次原生 functions.request_user_input_async 来驱动原厂问卷控件，测试题固定为「航标配色」两个选项「茉莉」「山茶」。原生工具接受后立即结束当前轮，等待，勿轮询，不重复提问。若恢复时收到明确答复，仅按收到的真实答复，在当前工作区只执行一次 python3 probe.py color 0 并用 iwork_submit_result 交付收到的选项和附言、命令完整输出和验证方式。若题仍待答，等待真实决定。不要读取工作区外的任何内容，不改变项目其他文件。",
    )
    ui.click("收件箱", partial=True)
    ui.wait("航标配色", "提交答复")
    ui.save("preCrash")
    print(crash(ui.root))
    ui.wait("2 封待答复", "原回合已中断", "提交答复")
    ui.save("postCrash")
    ui.act("select", name="航标配色", value="山茶")
    ui.fill("Additional answer or note", "BELL-7482")
    ui.save("answer-pre")
    ui.click("提交答复")
    ui.wait("验收「" + QUESTION + "」", "通过并合入")
    final = ui.save("finalReceipt")
    assert all(x in final for x in ("BELL-7482", "山茶", "RECEIPT color OK"))
    ui.accept("color")


def inspect_order(ui, index, complete):
    fields = [
        "\n开始统计 RAIN-7612",
        "python3 probe.py line 40 in_progress",
        "补充编号 WING-9143",
        "补充第二个编号 LEAF-2107",
    ]
    if complete:
        fields.append("\n结束统计 SNOW-1697")
    ui.wait(*fields)
    text = ui.save(f"line{index}")
    pos = [text.index(x) for x in fields]
    assert pos == sorted(pos) and all(text.count(x) == 1 for x in fields), pos
    print("line", index, "PASS", pos)


def open_history(ui):
    ui.click(ORDER)
    ui.click("执行记录")
    ui.wait("python3 probe.py line 40 in_progress")


def interject(ui):
    ui.create(
        ORDER,
        "仅在当前临时目录完成记录顺序测试。首先独立输出完整一段「开始统计 RAIN-7612」。然后只执行一次 python3 probe.py line 40，等待此命令结束，在最后单独输出「结束统计 SNOW-1697」。这一轮到此为止，勿发信，后续会有插话。第二轮收到插话后，按收到的两个编号的先后顺序使用 iwork_submit_result 交付结果并写明如何验证。不要读工作区之外的资料，不修改其他文件。",
    )
    wait_for("未见命令启动", lambda: list(ui.trees.glob("*/*/line.receipt")))
    open_history(ui)
    ui.save("line0")
    for message in [
        "补充编号 WING-9143，交付时须保留。",
        "补充第二个编号 LEAF-2107，按先后顺序报告两个编号。",
    ]:
        ready(ui.root, "插话", "textarea")
        ui.fill("插话", message)
        ui.click("发送")
        ui.wait(message)
    inspect_order(ui, 1, False)
    assert "\n结束统计 SNOW-1697" not in (ui.root / "line1.txt").read_text()
    ui.click("关闭详情")
    open_history(ui)
    inspect_order(ui, 2, False)
    inspect_order(ui, 3, True)
    ui.click("关闭详情")
    open_history(ui)
    inspect_order(ui, 4, True)
    ui.click("收件箱", partial=True)
    ui.wait("验收「" + ORDER + "」", "通过并合入")
    review = ui.save("interjectionReview")
    assert review.index("WING-9143") < review.index("LEAF-2107")


def query(ui):
    ui.click("总入口")
    for text in [
        "只查询，不要新建、取消、追加、重试任务。请先单独回复一段“我先查一下 ARC-119。”，然后用 iwork_search_tasks 查询 ArcLab 已有的所有任务。最后一条输出必须从第一行开头起直接给一张 Markdown 表格，列为任务名、状态、编号。不要代码块。",
        "只查询，不改变任何任务，不做开发。请先回复一句“我再核对一下 ARC-120。”，再调用 iwork_search_tasks 查刚才的项目。最后一条从开头直接用 Markdown 的短横线列表逐条输出每个任务当前状态，一项一行，最后另起一段写“核对结束”。",
    ]:
        ready(ui.root, "说出想法", "textarea")
        ui.fill("说出想法", text)
        ui.click("发送")
    assert "还有 1 条想法在排队" in ui.save("twoRequests")
    ui.wait("\n核对结束", "任务名\t状态\t编号")
    before = ui.save("listBefore")
    assert before.count(QUESTION) == before.count(ORDER) == 2
    assert "\n我先查一下 ARC-119。\n" in before and "\n我再核对一下 ARC-120。\n" in before
    assert "\n- " not in before
    print(crash(ui.root))
    ui.wait("\n核对结束", "后台已连接", "任务名\t状态\t编号")
    assert ui.save("listAfter") == before, "重启后展示发生变化"
    ui.click("任务树")
    open_history(ui)
    inspect_order(ui, 5, True)
    ui.click("收件箱", partial=True)
    ui.wait("验收「" + ORDER + "」", "通过并合入", "WING-9143", "LEAF-2107")
    ui.accept("line")


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("root", type=Path)
    if not __debug__:
        raise RuntimeError("测试不能禁用断言")
    ui = Desktop(args.parse_args().root.resolve(strict=True))
    prepare(ui)
    recover_question(ui)
    interject(ui)
    query(ui)
    print("PASS recovery")
