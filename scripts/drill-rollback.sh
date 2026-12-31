#!/usr/bin/env bash
# ADE 原位换版和停机演练。协议变化见 docs/decisions/0028-rollback-drill.md。
#
# 在临时目录里做，不碰本机的 iWork 数据与自启注册项：
#   1. 起后台 A
#   2. 两种已废弃的 ShutdownDaemon 调用都应收到 UNAVAILABLE，后台保持运行
#   3. 发送 SIGTERM，以 0 退出并写明原因
#   4. 换成另一个构建 B（macOS 换签名标识重签，Linux 末尾追加字节：映像身份必变）
#   5. 起 B → 状态 Ready，日志里就绪时的运行映像是 B
# 每一步打印命令与观察；任何一步不符就以 1 退出。退出码：0 通过；1 不符；2 环境问题。
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
command -v jq >/dev/null || { echo "drill-rollback: 需要 jq" >&2; exit 2; }

say() { printf '== %s\n' "$*"; }
bad() { printf 'drill-rollback: 不符：%s\n' "$*" >&2; exit 1; }

# 后台程序与调试工具都由本脚本自己构建（只 build example 不会产出后台程序，干净检出上会缺，1/F-6）
cargo build -q -p iwork-daemon --features dev --bin iwork-daemon --example lifecycle-tool || exit 2
BIN="${CARGO_TARGET_DIR:-$ROOT/target}/debug/iwork-daemon"
TOOL="${CARGO_TARGET_DIR:-$ROOT/target}/debug/examples/lifecycle-tool"
for f in "$BIN" "$TOOL"; do [ -x "$f" ] || { echo "drill-rollback: 构建之后找不到 $f" >&2; exit 2; }; done

WORK="$(cd "$(mktemp -d /tmp/iwd-XXXXXX)" && pwd -P)"
PID=""
cleanup() {
  [ -n "$PID" ] && kill -9 "$PID" 2>/dev/null || true
  rm -rf "$WORK"
}
trap cleanup EXIT
trap 'exit 143' TERM INT

export HOME="$WORK/home"
unset XDG_RUNTIME_DIR XDG_DATA_HOME XDG_CONFIG_HOME IWORK_DATA_DIR IWORK_WORK_ROOT
mkdir -p "$HOME"
if [ "$(uname -s)" = Darwin ]; then DATA="$HOME/Library/Application Support/iWork"; else DATA="$HOME/.local/share/iwork"; fi
RUN="$DATA/run"
APP="$WORK/app"; mkdir -p "$APP"

variant() { # <源> <目标> <标记>：造一个映像身份不同的拷贝
  cp "$1" "$2.tmp"
  if [ "$(uname -s)" = Darwin ]; then codesign -f -s - -i "dev.iwork.daemon.$3" "$2.tmp" 2>/dev/null
  else printf 'iwork-drill-%s' "$3" >> "$2.tmp"; fi
  mv "$2.tmp" "$2"
}
image_of() {
  if [ "$(uname -s)" = Darwin ]; then echo "cdhash:$(codesign -dvvv "$1" 2>&1 | sed -n 's/^CDHash=//p' | head -1)"
  else echo "sha256:$(sha256sum "$1" | cut -d' ' -f1)"; fi
}
phase() { jq -c '.phase' "$RUN/daemon.status.json" 2>/dev/null || echo null; }
wait_ready() { # <pid>
  for _ in $(seq 1 600); do
    if [ "$(jq -r '.pid' "$RUN/daemon.status.json" 2>/dev/null)" = "$1" ] && [ "$(phase)" = '"Ready"' ]; then return 0; fi
    sleep 0.1
  done
  bad "pid $1 没在 60s 内就绪：$(phase)"
}
last_ready_image() { grep '后台服务就绪' "$DATA/logs/daemon.log" | tail -1 | jq -r '.fields.image'; }

say "1. 装 A 并起 A"
variant "$BIN" "$APP/iwork-daemon" A
A_IMAGE="$(image_of "$APP/iwork-daemon")"
"$APP/iwork-daemon" --dev-trust >/dev/null 2>"$WORK/a.err" &
PID=$!
wait_ready "$PID"
echo "A pid $PID 就绪，运行映像 $(last_ready_image)"

[ "$(last_ready_image)" = "$A_IMAGE" ] || bad "就绪的不是 A"

check_retired_command() {
  local output code=0
  output="$("$TOOL" --run-dir "$RUN" shutdown "$@")" || code=$?
  printf 'shutdown %s 返回 %s（退出码 %s）\n' "$*" "$output" "$code"
  [ "$code" = 1 ] || bad "废弃命令应被拒"
  jq -e '.error == 7 and (.message | length > 0)' <<< "$output" >/dev/null || bad "应明确返回 UNAVAILABLE"
  kill -0 "$PID" && [ "$(phase)" = '"Ready"' ] || bad "被拒后后台应仍就绪"
}
say "2. 检查普通与强制旧停机请求"
check_retired_command
check_retired_command --cancel-running

say "3. 正常停止旧进程"
kill -TERM "$PID"
set +e; wait "$PID"; RC=$?; set -e; PID=""
echo "A 退出码 ${RC}；状态 $(phase)"
[ "$RC" = 0 ] || bad "正常停机应以 0 退出"
[ "$(phase)" = '{"Exited":{"code":"Stopped","reason":"Signal","message":null}}' ] || bad "应注明因信号正常停止"

say "4. 换成另一个构建 B"
variant "$BIN" "$APP/iwork-daemon" B
B_IMAGE="$(image_of "$APP/iwork-daemon")"
[ "$A_IMAGE" != "$B_IMAGE" ] || bad "两套程序需要不同映像"
echo "B 的映像 $B_IMAGE"

say "5. 起 B"
"$APP/iwork-daemon" --dev-trust >/dev/null 2>"$WORK/b.err" &
PID=$!
wait_ready "$PID"
[ "$(last_ready_image)" = "$B_IMAGE" ] || bad "就绪的不是 B：$(last_ready_image)"
echo "B pid $PID 就绪，运行映像 $(last_ready_image)"
kill -TERM "$PID"; wait "$PID"; PID=""

echo "drill-rollback: 通过"
