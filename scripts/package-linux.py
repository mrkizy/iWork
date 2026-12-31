#!/usr/bin/env python3
"""由已完成安装互认的 Linux 发布目录制作 Debian 包，解包后再次验证。"""
import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import tempfile

REPO = Path(__file__).resolve().parents[1]
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", REPO / "target")).resolve() / "release"
SOURCE = TARGET / "dist/linux/iwork"
CHECK = TARGET / "examples/check-install"
ENTRIES = ("iwork-client", "iwork-daemon", "ade/node")


def output(*args, **options):
    return subprocess.check_output(args, text=True, **options).strip()


def verify(root):
    subprocess.run([CHECK, root], check=True)
    for item in ENTRIES:
        if not os.access(root / item, os.X_OK):
            raise ValueError(f"缺失可执行文件 {item}")
    for name in ("claude-agent-acp", "codex-acp"):
        directory = root / "ade/node_modules/@agentclientprotocol" / name
        if not (directory / "package.json").is_file() or not (directory / "dist/index.js").is_file():
            raise ValueError(f"适配器不完整 {name}")
    if not (root / "ade/NODE-LICENSE").is_file():
        raise ValueError("缺少 Node 许可")
    hashes = {}
    for item in root.rglob("*"):
        if item.is_symlink() or not (item.is_dir() or item.is_file()):
            raise ValueError(f"包里只允许普通文件和目录 {item.name}")
        if item.is_file():
            with item.open("rb") as f:
                hashes[item.relative_to(root)] = hashlib.file_digest(f, "sha256").digest()
    return hashes


def package(staging):
    manifest = verify(SOURCE)
    arch = output("dpkg", "--print-architecture")
    version = json.loads((REPO / "client/src-tauri/tauri.conf.json").read_text())["version"]
    label = f"iwork_{version}_{arch}.deb"
    tree = staging / "debian/iwork"
    dest = tree / "opt/iwork"
    shutil.copytree(SOURCE, dest)
    # 开发环境采用私有暂存目录，系统安装需保证普通用户也能访问，用户数据不进包。
    for item in (tree / "opt").rglob("*"):
        item.chmod(0o755 if item.is_dir() or item.stat().st_mode & stat.S_IXUSR else 0o644)
    desktop = tree / "usr/share/applications/iWork.desktop"
    desktop.parent.mkdir(parents=True)
    desktop.write_text("""[Desktop Entry]
Type=Application
Name=iWork
Exec=/opt/iwork/iwork-client
Icon=iwork
Terminal=false
Categories=Development;
StartupWMClass=Iwork-client
""")
    subprocess.run(["desktop-file-validate", desktop], check=True)
    icon = tree / "usr/share/icons/hicolor/128x128/apps/iwork.png"
    icon.parent.mkdir(parents=True)
    shutil.copyfile(REPO / "client/src-tauri/icons/128x128.png", icon)
    metadata = f"""Package: iwork
Version: {version}
Architecture: {arch}
Maintainer: iWork ADE <ade@localhost.invalid>
Section: devel
Priority: optional
Description: Local task-oriented development environment for Claude Code and Codex
"""
    (staging / "debian/control").write_text("Source: iwork\n\n" + metadata)
    libraries = output("dpkg-shlibdeps", "-O", *(dest.relative_to(staging) / name for name in ENTRIES), cwd=staging)
    if not libraries.startswith("shlibs:Depends="):
        raise ValueError("无法确认应用的动态库依赖")
    control = tree / "DEBIAN/control"
    control.parent.mkdir()
    size = output("du", "-sk", tree).split()[0]
    control.write_text(metadata + f"Installed-Size: {size}\n"
                       f"Depends: {libraries.split('=', 1)[1]}, git, libnotify-bin, libunity9, xdg-utils\n")
    artifact = staging / label
    subprocess.run(["dpkg-deb", "--root-owner-group", "-Zxz", "-z5", "--threads-max=2",
                    "--build", tree, artifact], check=True)
    extracted = staging / "extracted"
    subprocess.run(["dpkg-deb", "-x", artifact, extracted], check=True)
    installed = extracted / "opt/iwork"
    if verify(installed) != manifest:
        raise ValueError("Debian 包与源目录的文件不一致")
    for item in extracted.rglob("*"):
        mode = stat.S_IMODE(item.stat().st_mode)
        if mode not in (0o644, 0o755) or (item.is_dir() and mode != 0o755):
            raise ValueError(f"安装权限异常 {item} {mode:o}")
    os.replace(artifact, SOURCE.parent / label)
    print(f"Debian 包已核对 {len(manifest)} 个程序及资源文件 {SOURCE.parent / label}")


if __name__ == "__main__":
    os.umask(0o022)
    with tempfile.TemporaryDirectory(dir=TARGET) as tmp:
        package(Path(tmp))
