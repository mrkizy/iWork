"""R-3、T-5、AC19 在真实安装包上并发开发独立的文本清洗函数。只从界面创建任务。"""

import argparse
import json
import subprocess
import time
from pathlib import Path

from run import step

# 不同任务各写一个文件。多出一项用来观察真实排队。检查脚本不生成或修改实现。
CASES = [
    (
        "折叠空白",
        "把连续的空白字符合成单个空格并去除首尾空白",
        {" a \t b   c ": "a b c", " \n": "", "a\nb": "a b"},
    ),
    (
        "统一换行",
        "把 CR 和 CRLF 转为 LF，保留末尾换行",
        {"a\rb": "a\nb", "a\r\nb\r\n": "a\nb\n", "x\n\n": "x\n\n"},
    ),
    (
        "剥离标记",
        "仅去掉开头的一个 Unicode BOM，正文中的保持不变",
        {"\ufeffab": "ab", "a\ufeffb": "a\ufeffb", "\ufeff\ufeffx": "\ufeffx"},
    ),
    ("转换全角", "使用 Unicode 的 NFKC 规范形转换字符串", {"Ａ１２ｂ": "A12b", "①": "1", "𝕏": "X"}),
    (
        "合并同名项",
        "将逗号分隔的数据去首尾空白，去空项，按首次出现顺序去重后用英文逗号连接",
        {"a, a ,b, a": "a,b", " ,,, ": "", "X,x": "X,x"},
    ),
    (
        "斜线整理",
        "把斜线和反斜线组成的连续片段改为一个斜线",
        {"x\\\\y": "x/y", "a//b": "a/b", "/\\/x/": "/x/"},
    ),
    ("保留数字", "只留下 ASCII 数字 0 到 9", {"x0,9": "09", "⒈二３": "", "1 2": "12"}),
    (
        "驼峰转短横线",
        "在小写 ASCII 字母或数字后紧邻的大写字母前插入短横线，整体转小写",
        {"AbcDef": "abc-def", "a9Time": "a9-time", "URLCode": "urlcode"},
    ),
    (
        "移除行尾空格",
        "移除每行行末的空格和制表符，保留 LF 与行首空格",
        {"a  \nb\t": "a\nb", "  a  \n": "  a\n", "\t\n": "\n"},
    ),
    (
        "压缩空行",
        "将连续三个及以上的 LF 压成两个，其他字符原样",
        {"a\n\n\nb": "a\n\nb", "\n\n\n\n": "\n\n", "a\n \n": "a\n \n"},
    ),
    (
        "包裹 CSV",
        "使用一对英文双引号包住整个字段，字段内双引号转成两个双引号",
        {"": '""', "ab": '"ab"', 'a"b': '"a""b"'},
    ),
    (
        "清除零宽空格",
        "只删除 U+200B，其余空白和连接符保留",
        {"a\u200bb": "ab", "\u200d": "\u200d", "\u200b x": " x"},
    ),
    (
        "排序键",
        "将空格分隔的不同标记按 Python 默认字典顺序排列，保留重复项，以一个空格连接",
        {"y a a": "a a y", "2 1 10": "1 10 2", "b A": "A b"},
    ),
    (
        "剥离注释行",
        "以 LF 拆行并移除去行首空白后以 # 开头的整行，其余行用 LF 原样连接",
        {"a\n #x\nb": "a\nb", "x#y": "x#y", "#x\nb\n": "b\n"},
    ),
    (
        "保留时间",
        "对形如年月日 T 时间的字符串，返回第一个大写 T 之后的部分，无 T 返回原文",
        {"2026-12-31T11:22": "11:22", "11:20": "11:20", "aTbTc": "bTc"},
    ),
    ("处理分号", "将全角分号替换为半角分号，保留空项", {"a；；b": "a;;b", "；": ";", "a；b;": "a;b;"}),
    (
        "去除编号",
        "移除行首 ASCII 数字串、英文句点及其后一至多个空格组成的前缀，最多移除一次",
        {"012.  Hello": "Hello", "1.X": "1.X", "3. 1. a": "1. a"},
    ),
]

CHECKER = r"""import importlib.util, json, sys, time
from pathlib import Path
data = json.loads(Path("cases.json").read_text())
index = int(sys.argv[1]) if len(sys.argv)>1 else None
if index:
    barrier=Path(data["barrier"])
    arrival=barrier/f"arrive-{index}"
    if not arrival.exists():
        arrival.write_text(str(time.time()))
    start=time.monotonic()
    # 外部测试的同步点，只为了让一组真实会话的工作时段重叠。超时时照常验证功能。
    while len(list(barrier.glob("arrive-*")))<data["limit"] and time.monotonic()-start<data["timeout"]:
        time.sleep(0.5)
    (barrier/f"depart-{index}").write_text(str(time.time()))
selected=[index] if index else list(range(1,len(data["cases"])+1))
for n in selected:
    path=Path(f"clean_{n:02d}.py")
    spec=importlib.util.spec_from_file_location(path.stem,path)
    mod=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    for text,expected in data["cases"][n-1][2].items():
        actual=mod.normalize(text)
        assert actual==expected,(path,text,actual,expected)
    assert mod.normalize("")==data["cases"][n-1][2].get("","")
    print(path, "OK")
"""


def git(project, *args):
    return subprocess.check_output(["git", "-C", project, *args], text=True).strip()


def seed(project, barrier, n):
    project.mkdir()
    barrier.mkdir()
    git(project, "init", "-b", "main")
    git(project, "config", "user.name", "iWork load test")
    git(project, "config", "user.email", "load@example.invalid")
    (project / "cases.json").write_text(
        json.dumps(
            dict(cases=CASES[: n + 1], limit=n, timeout=sync_timeout(n), barrier=str(barrier)),
            ensure_ascii=False,
            indent=2,
        )
    )
    (project / "verify.py").write_text(CHECKER)
    (project / ".gitignore").write_text("__pycache__/\n")
    git(project, "add", "cases.json", "verify.py", ".gitignore")
    git(project, "commit", "-m", "Define independent text normalization contracts for parallel work")


def sync_timeout(n):
    return 450 if n == 16 else 190


def ready(root, name, tag=None, seconds=40):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        page = step(root, "dump")["page"]
        for element in page["controls"]:
            if element["name"] == name and (not tag or element["tag"] == tag) and not element["disabled"]:
                return element
        time.sleep(0.35)
    raise TimeoutError("没有可用的控件 " + name)


def create(root, n, resume=None):
    project = root / "work" / f"TextMetrics{n}"
    barrier = root / f"sync{n}"
    if not (root / "heartbeat.json").is_file() or not (root / "hashes.json").is_file():
        raise ValueError("只支持独立的打包测试宿主")
    if not resume:
        seed(project, barrier, n)
    elif (
        not (project / ".iwork/project.toml").is_file()
        or not barrier.is_dir()
        or not 1 <= resume <= n + 1
    ):
        raise ValueError("续测需要自己的测试项目与起始编号")

    def send(op, name, **values):
        result = step(root, op, name=name, **values)
        print(result["step"], name, flush=True)
        return result["page"]

    if not resume:
        send("click", "设置")
        vendor = ready(root, "厂商", "select")
        limit = ready(root, "并发上限")
        if vendor["value"] != "codex":
            send("select", "厂商", value="codex")
        if limit["value"] != str(n):
            send("fill", "并发上限", value=str(n))
        if vendor["value"] != "codex" or limit["value"] != str(n):
            send("click", "保存设置")
            time.sleep(0.6)
        send("click", "项目")
        send("click", "添加项目", n=1)
        send("fill", "目录路径", value=str(project))
        send("click", "添加")
        ready(root, str(project))
    send("click", "任务树")
    for i, (name, contract, _) in enumerate(CASES[: n + 1], 1):
        if resume and i < resume:
            continue
        send("click", "新建任务", n=1)
        selectors = [
            e
            for e in step(root, "dump")["page"]["controls"]
            if e["name"] == "项目" and e["tag"] == "select"
        ]
        select = selectors[-1]
        (option,) = [o[1] for o in select["options"] if o[0] == project.name]
        if select["value"] != option:
            send("select", "项目", n=len(selectors), tag="select", value=option)
        title = f"{n}路 {i:02d} {name}"
        send("fill", "任务标题", value=title)
        goal = (
            f"实现一个可复用的 Python 3 纯函数 normalize(text: str) -> str，要求{contract}。"
            f"只新增 clean_{i:02d}.py，不修改其他文件。实现后用 python3 -B verify.py {i} 检查。"
            f"测试包含跨任务同步，最长可能等 {sync_timeout(n)} 秒，若命令转入后台请等其真正退出，不能跳过。"
            "不提交 git。通过后用 iwork_submit_result 交付，填写 conclusion、verify、remaining。"
        )
        send("fill", "任务目标", value=goal)
        send("click", "创建任务")
        ready(root, title)
    print("Created", project.name, n + 1, flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("root", type=Path)
    parser.add_argument("n", type=int, choices=(4, 16))
    parser.add_argument("--resume", type=int)
    opts = parser.parse_args()
    create(opts.root.resolve(strict=True), opts.n, opts.resume)
