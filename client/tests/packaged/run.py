"""macOS 上使用真实的发布包和真实后台进行托管测试。每次只操作隔离的测试目录。"""
import base64
import datetime
import hashlib
import json
import mimetypes
import os
import plistlib
import shutil
import signal
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
APP = REPO / "target/release/dist/unsigned/iWork.app"


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def write_plist(path, **values):
    path.write_bytes(plistlib.dumps(values))


def build(root, app_id):
    dev = Path(output("xcode-select", "-p")) / "Platforms/MacOSX.platform/Developer"
    frameworks = dev / "Library/Frameworks"
    libs = dev / "usr/lib"
    target = root / "DesktopTests.xctest"
    contents = target / "Contents"
    exe = contents / "MacOS/DesktopTests"
    exe.parent.mkdir(parents=True)
    resources = contents / "Resources"
    resources.mkdir()
    shutil.copy(HERE / "page.js", resources)
    shutil.copy(HERE / "measure.js", resources)
    shutil.copy(HERE / "stream.js", resources)
    write_plist(contents / "Info.plist", CFBundleIdentifier="dev.iwork.ade.tests",
                CFBundleName="DesktopTests", CFBundlePackageType="BNDL", CFBundleVersion="1",
                CFBundleShortVersionString="1.0", CFBundleExecutable=exe.name)
    subprocess.run(["xcrun", "swiftc", "-module-name", "DesktopTests", "-swift-version", "5",
                    "-warnings-as-errors", "-F", frameworks, "-I", libs, "-L", libs,
                    "-Xlinker", "-rpath", "-Xlinker", frameworks,
                    "-Xlinker", "-rpath", "-Xlinker", libs,
                    "-emit-library", "-Xlinker", "-bundle", "-o", exe, HERE / "Desktop.swift",
                    HERE / "NativeTyping.swift"], check=True)
    subprocess.run(["codesign", "--sign", "-", "--force", target], check=True)
    spec = root / "Desktop.xctestrun"
    bootstrap = {"DYLD_FRAMEWORK_PATH": str(frameworks),
                 "DYLD_LIBRARY_PATH": str(libs),
                 "DYLD_INSERT_LIBRARIES": str(libs / "libXCTestBundleInject.dylib"),
                 "XCInjectBundleInto": str(root / "iWork.app/Contents/MacOS/iwork-client")}
    environment = {
        "IWORK_DATA_DIR": str(root / "data"), "IWORK_WORK_ROOT": str(root / "work"),
        "IWORK_TEST_RUN": str(root), "PATH": os.environ["PATH"],
    }
    if "IWORK_LOG" in os.environ:
        environment["IWORK_LOG"] = os.environ["IWORK_LOG"]
    test = dict(BlueprintName="DesktopTests", ProductModuleName="DesktopTests",
                TestHostPath=str(root / "iWork.app"), TestBundlePath=str(target),
                TestHostBundleIdentifier=app_id, IsAppHostedTestBundle=True,
                TestingEnvironmentVariables=bootstrap, EnvironmentVariables=environment,
                IsUITestBundle=False, IsEnabled=True, ParallelizationEnabled=False)
    write_plist(spec, __xctestrun_metadata__={"FormatVersion": 2},
                TestConfigurations=[dict(Name="macOS", IsEnabled=True, TestTargets=[test])],
                TestPlan={"Name": "iWork", "IsDefault": True}, CodeCoverageBuildableInfos=[])
    return spec


def fault_daemon(root):
    """Only a daemon belonging to this purpose-built, isolated host is eligible."""
    if not (root / "allow-fault-test").is_file():
        raise ValueError("这个实例没有启用故障测试")
    info = json.loads((root / "data/run/daemon.lock").read_text())
    pid = int(info["pid"])
    if pid < 2:
        raise ValueError("无效进程号")
    expected = root / "iWork.app/Contents/MacOS/iwork-daemon"
    proc = subprocess.run(["ps", "-p", str(pid), "-o", "state=,comm="], capture_output=True, text=True)
    if proc.returncode == 1 and not proc.stdout.strip():
        return None
    proc.check_returncode()
    parts = proc.stdout.strip().split(maxsplit=1)
    if parts and parts[0].startswith("Z"):
        return None
    if len(parts) != 2 or Path(parts[1]).resolve() != expected:
        raise ValueError("进程不属于测试副本")
    return pid


def crash(root):
    old = fault_daemon(root)
    if old is None:
        raise ValueError("测试后台未运行")
    now = time.time()
    os.kill(old, signal.SIGKILL)
    result = dict(started=now, killed=old)
    try:
        for _ in range(300):
            time.sleep(0.1)
            try:
                pid = fault_daemon(root)
                phase = json.loads((root / "data/run/daemon.status.json").read_text())["phase"]
            except (FileNotFoundError, json.JSONDecodeError):
                continue
            if pid is not None and pid != old and phase == "Ready":
                result.update(restarted=pid, ready=time.time())
                return result
        raise TimeoutError("客户端未能拉起后台")
    finally:
        with (root / "faults.jsonl").open("a") as log:
            print(json.dumps(result), file=log)


def stage(root, source=APP):
    """Requires a fresh directory. Never targets a user's existing application or database."""
    os.umask(0o077)
    root.mkdir()
    for name in ("work", "data", "steps"):
        (root / name).mkdir()
    if seed := os.environ.get("IWORK_TEST_FIXTURE"):
        # 仅接收已停写的合成测试样本。绝不直接在原库上做升级或压力测试。
        original = Path(seed).resolve(strict=True)
        db = original / "iwork.db"
        if not (original / ".synthetic-fixture").is_file() or not db.is_file() or db.is_symlink():
            raise ValueError("未标记的测试样本")
        if any(original.glob("iwork.db-*")):
            raise ValueError("只接受已关闭且检查点完成的测试样本")
        shutil.copyfile(db, root / "data/iwork.db")
    rev = os.environ.get("IWORK_TEST_COMMIT", "HEAD")
    with open(root / "commit", "w") as dest:
        dest.write(output("git", "-C", REPO, "rev-parse", "--verify", "--end-of-options", rev+"^{commit}") + "\n")
    fault_test = os.environ.get("IWORK_FAULT_TEST") == "1"
    reopen_test = os.environ.get("IWORK_REOPEN_TEST") == "1"
    if reopen_test:
        if fault_test:
            raise ValueError("重开客户端测试与强杀后台测试使用不同宿主")
        (root / "allow-reopen-test").touch(exist_ok=False)
    if fault_test:
        (root / "allow-fault-test").touch(exist_ok=False)
    bundle = root / "iWork.app"
    subprocess.run(["cp", "-cR", source, bundle], check=True)
    binary = bundle / "Contents/MacOS"
    names = ("iwork-client", "iwork-daemon")
    hashes = {f: hashlib.sha256((binary / f).read_bytes()).hexdigest() for f in names}
    (root / "hashes.json").write_text(json.dumps(hashes))
    # XCTest 按包标识选择宿主。并行测试更换副本 Info.plist 的包标识，禁止更换程序和资源。
    plist = bundle / "Contents/Info.plist"
    app_id = "dev.iwork.client"
    if os.environ.get("IWORK_PARALLEL_TEST") == "1":
        app_id += ".test" + hashlib.sha256(str(root).encode()).hexdigest()[:12]
        subprocess.run(["plutil", "-replace", "CFBundleIdentifier", "-string", app_id, plist], check=True)
    if any(hashlib.sha256((source / "Contents/MacOS" / name).read_bytes()).hexdigest() != digest
           for name, digest in hashes.items()):
        raise RuntimeError("测试副本和原包程序摘要不一致")
    return build(root, app_id), binary


def exercise(root, spec, name):
    subprocess.run(["xcodebuild", "test-without-building", "-xctestrun", spec,
                    "-destination", "platform=macOS", "-parallel-testing-enabled", "NO",
                    "-test-timeouts-enabled", "NO", "-resultBundlePath", root / name],
                   cwd=root, check=True)


def launch(root, source=APP):
    spec, binary = stage(root, source)
    fault_test = (root / "allow-fault-test").is_file()
    reopen_test = (root / "allow-reopen-test").is_file()
    (root / "start").write_text(datetime.datetime.now(datetime.timezone.utc).isoformat())
    env = dict(os.environ, IWORK_DATA_DIR=str(root / "data"), IWORK_WORK_ROOT=str(root / "work"))
    with open(root / "daemon.log", "w") as log:
        daemon = subprocess.Popen([binary / "iwork-daemon"], cwd=root / "work",
                                  stderr=subprocess.STDOUT, stdout=log, env=env)
    try:
        ready = root / "data/run/daemon.status.json"
        for _ in range(300):
            if daemon.poll() is not None:
                raise RuntimeError("后台退出，请看 daemon.log")
            if ready.is_file() and json.loads(ready.read_text())["phase"] == "Ready":
                break
            time.sleep(0.1)
        else:
            raise TimeoutError("等待后台超时")
        exercise(root, spec, "Tests.xcresult")
        if reopen_test:
            # 不关后台，不复制数据库。新客户端从 1 开始读取自己的操作，不重放前一次的按键。
            for name in ("steps", "heartbeat.json", "client.pid"):
                (root / name).rename(root / ("first-" + name))
            (root / "steps").mkdir()
            (root / "awaiting-reopen").touch(exist_ok=False)
            for _ in range(2400):
                if daemon.poll() is not None:
                    raise RuntimeError("退出桌面后后台也已退出")
                if (root / "request-reopen").is_file():
                    exercise(root, spec, "Reopened.xcresult")
                    break
                time.sleep(0.1)
            else:
                raise TimeoutError("没有收到重开请求")
    finally:
        if daemon.poll() is None:
            daemon.terminate()
        daemon.wait(timeout=30)
        if fault_test and (root / "data/run/daemon.lock").is_file():
            pid = fault_daemon(root)
            if pid is not None and pid != daemon.pid:
                os.kill(pid, signal.SIGTERM)


def step(root, op, **opts):
    directory = root / "steps"
    previous = max([int(p.stem) for p in directory.glob("*.json")], default=0)
    slot = directory / f"{previous + 1:05d}"
    tmp = slot.with_suffix(".new")
    tmp.write_text(json.dumps(dict(op=op, **opts), ensure_ascii=False))
    tmp.rename(slot.with_suffix(".json"))
    result = slot.with_suffix(".result")
    for _ in range(1800):
        if result.exists():
            ack = json.loads(result.read_text())
            if "error" in ack:
                raise ValueError(ack["error"])
            return ack
        time.sleep(0.05)
    raise TimeoutError(f"测试窗口未响应 {slot.name}")


def main():
    where, op, *args = sys.argv[1:]
    root = Path(where).resolve()
    if op == "launch":
        launch(root, Path(args[0]).resolve() if args else APP)
        return
    if op == "crash":
        print(json.dumps(crash(root)))
        return
    options = json.loads(args[0]) if args else {}
    if op == "paste":
        file = Path(options.pop("file"))
        options.update(filename=file.name, bytes=base64.b64encode(file.read_bytes()).decode(),
                       mime=mimetypes.guess_type(file.name)[0] or "application/octet-stream")
    ack = step(root, op, **options)
    print(json.dumps(ack, ensure_ascii=False))


if __name__ == "__main__":
    main()
