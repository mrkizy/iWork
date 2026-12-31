"""在 macOS 的复制包上进行首屏、导航和初始化检查。仅从页面发送操作。"""
from pathlib import Path
import os
import subprocess
import sys
import tempfile
import time
from run import APP, HERE, step


def smoke(root):
    project = root.parent / "example"
    project.mkdir()
    (project / "hello.txt").write_text("iWork ADE\n")
    host = subprocess.Popen([sys.executable, HERE / "run.py", root, "launch", APP],
                            env=dict(os.environ, IWORK_PARALLEL_TEST="1"))
    try:
        for _ in range(360):
            if host.poll() is not None:
                raise RuntimeError("测试宿主退出")
            if (root / "heartbeat.json").exists():
                break
            time.sleep(0.5)
        else:
            raise TimeoutError("没有观察到窗口心跳")
        def wait_for(value, cycles=50):
            for _ in range(cycles):
                page = step(root, "dump")["page"]
                if value in page["text"] or any(c["name"] == value for c in page["controls"]):
                    return page
                time.sleep(0.3)
            raise AssertionError(f"未出现 {value}")
        wait_for("后台已连接")
        wait_for("说出想法")
        for name in ("收件箱", "任务树", "设置", "项目"):
            step(root, "click", name=name)
        step(root, "click", name="添加项目", n=1)
        step(root, "fill", name="目录路径", value=str(project))
        step(root, "click", name="添加")
        wait_for("初始化并添加")
        if (project / ".git").exists():
            raise AssertionError("尚未同意初始化，不应修改仓库")
        step(root, "click", name="初始化并添加")
        wait_for("example")
        assert (project / ".iwork/project.toml").is_file()
        assert subprocess.check_output(["git", "-C", project, "show", "HEAD:hello.txt"]) == b"iWork ADE\n"
    finally:
        if host.poll() is None and (root / "client.pid").is_file():
            step(root, "finish")
        if host.wait(timeout=60) != 0:
            raise RuntimeError("测试宿主异常退出")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="iw-", dir="/tmp") as directory:
        smoke(Path(directory) / "host")
