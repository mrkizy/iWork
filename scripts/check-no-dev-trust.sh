#!/usr/bin/env bash
# 在默认依赖图、发布程序和真实启动行为中检查开发信任。
# 开启 dev 的同一份源码须被同一检查识别。打包文件可用 --artifacts 追加。
#       scripts/check-no-dev-trust.sh --graph-only       只跑 ①（lint job 用，不构建）
#       scripts/check-no-dev-trust.sh --artifacts F...   ② 额外检查这些文件（Tauri 打包产物）
# 退出码：0 通过；1 违规；2 环境问题。
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
command -v jq >/dev/null || { echo "check-no-dev-trust: 需要 jq" >&2; exit 2; }

GRAPH_ONLY=0
ARTIFACTS=()
while [ $# -gt 0 ]; do
  case "$1" in
    --graph-only) GRAPH_ONLY=1; shift ;;
    --artifacts) shift; while [ $# -gt 0 ] && [ "${1#--}" = "$1" ]; do ARTIFACTS+=("$1"); shift; done ;;
    *) echo "check-no-dev-trust: 未知参数 ${1}" >&2; exit 2 ;;
  esac
done

# ① feature 图
echo "== ① feature 图"
GUARDED='["iwork-ipc","iwork-client-core","iwork-daemon","iwork-client"]'
meta="$(cargo metadata --format-version 1 --locked)" || { echo "check-no-dev-trust: cargo metadata 失败" >&2; exit 2; }
bad="$(printf '%s' "$meta" | jq -r --argjson guarded "$GUARDED" '
  . as $m
  | [$m.packages[] | select(.source == null) | {id, name}] as $local
  | $m.resolve.nodes[]
  | . as $n
  | ($local[] | select(.id == $n.id) | .name) as $name
  | select($guarded | index($name))
  | select($n.features | index("dev"))
  | $name')"
if [ -n "$bad" ]; then
  echo "check-no-dev-trust: 下列 crate 在工作区默认构建下开了 dev feature：" >&2
  echo "$bad" >&2
  exit 1
fi
echo "通过：iwork-ipc、iwork-client-core、iwork-daemon、iwork-client 都没有开 dev"
[ "$GRAPH_ONLY" -eq 1 ] && exit 0

EXE=""
case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) EXE=".exe" ;; esac
BIN="target/release/iwork-daemon${EXE}"
PATTERNS=('dev-trust' 'IWORK_DEV_')
count() { grep -a -c -- "$2" "$1" || true; }
# 文件里出现任何一条字样就报出来、返回 1
scan() {
  local f="$1" p n bad=0
  for p in "${PATTERNS[@]}"; do
    n="$(count "$f" "$p")"
    echo "${f}：${p} ${n} 处"
    [ "$n" -eq 0 ] || bad=1
  done
  return "$bad"
}
# 阳性对照：开了测试 feature 的构建里必须 grep 得到它那条字样，并且 scan 判它红（证明扫描真能识别）
positive() {
  local f="$1" p="$2" n
  n="$(count "$f" "$p")"
  echo "${f}：${p} ${n} 处（阳性对照）"
  [ "$n" -gt 0 ] || { echo "check-no-dev-trust: 阳性对照失败：${f} 里 grep 不到 ${p}，grep 证明不了任何事" >&2; exit 2; }
  if scan "$f" >/dev/null; then
    echo "check-no-dev-trust: 阳性对照失败：scan 没把 ${f} 判红" >&2; exit 2
  fi
}
build() {
  local log
  log="$(cargo build --release --locked "$@" 2>&1)" || {
    echo "check-no-dev-trust: 构建失败：cargo build --release --locked $*" >&2
    printf '%s\n' "$log" | tail -20 >&2
    exit 2
  }
}
# ② 产物：先构建开测试 feature 的版本做阳性对照，再构建发布版（同一路径，后者覆盖前者）
echo "== ② 产物字符串"
build -p iwork-daemon --features dev
positive "$BIN" 'dev-trust'
positive "$BIN" 'IWORK_DEV_'
build -p iwork-daemon
for f in "$BIN"; do
  scan "$f" || { echo "check-no-dev-trust: release 的 ${f} 里有开发字样" >&2; exit 1; }
done
for f in ${ARTIFACTS[@]+"${ARTIFACTS[@]}"}; do
  [ -f "$f" ] || { echo "check-no-dev-trust: 找不到产物 ${f}" >&2; exit 2; }
  scan "$f" || { echo "check-no-dev-trust: 打包产物 ${f} 里有开发字样" >&2; exit 1; }
done
# ③ 行为：发布进程收到 --dev-trust 拒绝启动、不留 socket。家目录与运行目录都指到临时目录。
echo "== ③ 发布进程拒绝 --dev-trust"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
set +e
HOME="$tmp" XDG_RUNTIME_DIR="$tmp/run" XDG_DATA_HOME="$tmp/data" "$BIN" --dev-trust >"$tmp/out" 2>"$tmp/err"
code=$?
set -e
echo "退出码 ${code}；stderr：$(cat "$tmp/err")"
[ "$code" -ne 0 ] || { echo "check-no-dev-trust: release 后台接受了 --dev-trust" >&2; exit 1; }
grep -q '未知参数' "$tmp/err" || { echo "check-no-dev-trust: stderr 里没有「未知参数」" >&2; exit 1; }
socks="$(find "$tmp" -name '*.sock' | wc -l | tr -d ' ')"
[ "$socks" -eq 0 ] || { echo "check-no-dev-trust: 拒绝启动却留下了 socket" >&2; exit 1; }
echo "check-no-dev-trust: 三步全部通过"
