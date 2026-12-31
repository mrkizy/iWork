"""在 Linux 测试主机使用独立 Xvfb 桌面启动已装配的发布目录。

xvfb-run -a -s "-screen 0 1440x900x24" dbus-run-session -- python3 linux.py RUN PACKAGE [FIXTURE]
加 --native 时仅从 X11 操作，完全不装入 GTK 测试模块。仅用于独立测试账号。
"""
import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import shlex
import shutil
import signal
import subprocess
import time

HERE = Path(__file__).resolve().parent


def controls(directory):
    args = shlex.split(subprocess.check_output(["pkg-config", "--cflags", "--libs",
                                               "webkit2gtk-4.1"], text=True))
    module = directory / "test.so"
    subprocess.run(["cc", "-Wall", "-Wextra", "-Werror", "-O2", "-shared", "-fPIC",
                    HERE / "desktop-gtk.c", "-o", module, *args], check=True)
    script = (HERE / "desktop-gtk.js").read_text()
    for filename in ["page.js", "measure.js"]:
        script = script.replace(f"/* {filename} */", (HERE / filename).read_text())
    (directory / "desktop.js").write_text(script)
    return str(module)


def end_daemon(directory, binary):
    lock = directory / "data/run/daemon.lock"
    if not lock.exists():
        return
    pid = int(json.loads(lock.read_text())["pid"])
    exe = Path(f"/proc/{pid}/exe")
    if pid > 1 and exe.exists() and exe.resolve() == binary / "iwork-daemon":
        os.kill(pid, signal.SIGTERM)
        for _ in range(300):
            if not exe.exists():
                return
            time.sleep(0.1)
        raise TimeoutError("后台未退出")


def launch(root, package, fixture, native, installed):
    os.umask(0o077)
    root.mkdir()
    for name in ("data", "work", "steps"):
        (root / name).mkdir()
    if fixture:
        original = fixture.resolve(strict=True)
        db = original / "iwork.db"
        if not (original / ".synthetic-fixture").is_file() or db.is_symlink() or any(original.glob("iwork.db-*")):
            raise ValueError("只支持已关闭的合成样本")
        shutil.copyfile(db, root / "data/iwork.db")
    if installed:
        if not native or package != Path("/opt/iwork"):
            raise ValueError("只支持在独立测试账号使用已安装的 /opt/iwork 做原生测试")
        binary = package
    else:
        binary = root / "iwork"
        shutil.copytree(package, binary)
    hashes = {}
    for name in ("iwork-client", "iwork-daemon", "ade/node", "iwork-manifest.json"):
        hashes[name] = hashlib.sha256((binary / name).read_bytes()).hexdigest()
        if hashes[name] != hashlib.sha256((package / name).read_bytes()).hexdigest():
            raise ValueError("测试副本与源文件不一致")
    (root / "hashes.json").write_text(json.dumps(hashes))
    env = dict(os.environ, IWORK_DATA_DIR=str(root / "data"), IWORK_WORK_ROOT=str(root / "work"))
    if not native:
        env.update(IWORK_TEST_RUN=str(root), GTK_MODULES=controls(root))
    variables = ("DISPLAY", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR")
    (root / "display").write_text("".join(f"export {k}={shlex.quote(env[k])}\n" for k in variables if k in env))
    desktop = subprocess.Popen(["openbox"], cwd=root, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        with (root / "client.log").open("w") as output:
            (root / "start").write_text(datetime.now(timezone.utc).isoformat())
            client = subprocess.Popen([binary / "iwork-client"], cwd=root / "work",
                                      env=env, stdout=output, stderr=subprocess.STDOUT)
            (root / "client.pid").write_text(str(client.pid))
            try:
                deadline = time.monotonic() + 36000
                while client.poll() is None and time.monotonic() < deadline:
                    stop = root / "stop"
                    if stop.exists():
                        return
                    if not native:
                        requests = max((root / "steps").glob("*.result"), default=None)
                        if requests and json.loads(requests.with_suffix(".json").read_text())["op"] == "finish":
                            return
                    time.sleep(0.3)
                raise RuntimeError(f"客户端提前退出或测试超时，退出码 {client.poll()}")
            finally:
                if client.poll() is None:
                    subprocess.run(["xdotool", "search", "--onlyvisible", "--pid", str(client.pid),
                                    "windowactivate", "key", "alt+F4"], check=False, timeout=5)
                    try:
                        client.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        client.terminate()
                        client.wait(timeout=10)
                end_daemon(root, binary)
    finally:
        if desktop.poll() is None:
            desktop.terminate()
        desktop.wait(timeout=10)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("root", type=Path)
    parser.add_argument("package", type=Path)
    parser.add_argument("fixture", nargs="?", type=Path)
    parser.add_argument("--native", action="store_true")
    parser.add_argument("--installed", action="store_true")
    args = parser.parse_args()
    launch(args.root.resolve(), args.package.resolve(strict=True), args.fixture, args.native, args.installed)
