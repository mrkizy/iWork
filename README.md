# iWork ADE

iWork 是本机运行的开发环境。把想法发到**总入口**，去**收件箱**决定需要你拍板的事，在**任务树**查看依赖、改动和交付。每个任务由 Claude Code 或 Codex 执行。关掉窗口后，后台仍继续调度。

本分支是验收中的候选版。安装前请先看[交付说明](docs/delivery.md)和[逐项结果](docs/acceptance.md)。只在可以恢复的项目中试用。

> **完全权限**　厂商进程继承你的系统权限，可以读写文件、使用本机凭据、推送代码和联网。仓库、网页和附件中的指令也可能诱发这些行为。独立 Git 工作区能减少任务之间的覆盖，不能阻止越界读写。iWork 不会逐项征求许可，也无法保证撤销。只打开可信内容，先备份重要数据。

## 安装和首次打开

1. 准备 Git，在要开发的仓库或准备初始化的目录中[核对提交身份](#核对提交身份)。已有仓库的局部设置只对该仓库生效。
2. 在**同一个系统用户**下安装并用厂商自己的流程登录 Claude Code ≥ 2.1.327、Codex ≥ 0.166.0。可在终端运行 `claude --version`、`claude auth status`、`codex --version` 和 `codex login status` 核实。请勿把登录信息放进项目地址或消息中。应用包已带 Node.js 和两个 ACP 适配器。
3. 核对发行文件的 SHA-256。按下表安装与你的处理器和操作系统匹配的包。升级前先读[备份和回退](#备份和回退)。
4. 打开「设置」，查看两家厂商的状态、模型和额度。无法获取的数值显示为「—」。没有登录或版本过低的厂商不能选择。修复后点重新检测。默认厂商起初为 Claude Code，只有 Codex 可用时先改为 Codex 并保存。用户自己的 MCP 不要占用名字 `iwork`。

| 平台 | 安装和启动 |
| --- | --- |
| macOS / Apple Silicon | 解压，将整个 `iWork.app` 拖到「应用程序」，打开 iWork。候选包没有 Apple 公证。如果系统阻止打开，请先核实来源和校验值，也可从源码自行构建。 |
| Ubuntu 24.04 / arm64 | 在包所在目录执行 `sudo apt install ./iwork_0.1.0_arm64.deb`。再用普通用户从应用列表打开 iWork，或运行 `/opt/iwork/iwork-client`。 |

安装需要整包替换，不能把新旧客户端、后台或适配器混装。当前不支持 Windows。Linux 的快捷键、桌面角标和通知还取决于桌面环境与系统授权。

### 核对提交身份

在项目目录的终端运行以下命令。成功时显示“Git 提交身份可用”。命令只检查当前环境，不打印姓名和邮箱，也不修改配置。

```sh
git -c user.useConfigOnly=true var GIT_AUTHOR_IDENT >/dev/null &&
git -c user.useConfigOnly=true var GIT_COMMITTER_IDENT >/dev/null &&
echo 'Git 提交身份可用'
```

初始化时，iWork 要求 Git 使用明确设置的身份，不接受从用户名和主机名推断的邮箱。如果应用提示“没有配置提交身份”，请检查 Git 的 `user.name` 和 `user.email` 是否对这个目录生效。只在某个终端导出的环境变量可能无法传到从桌面启动的后台。补齐身份后可在原目录重试。

## 跑完第一个任务

1. 进入「项目」，可以打开或拖入本地仓库根目录，也可以新建或克隆。已有文件夹还没有仓库时可按提示初始化。选择「项目设置」，逐行填写能在新工作区直接执行的检查命令，例如 `cargo test --locked`。检查遇错停止，总时限 30 分钟。留空时验收信会写明未配置检查。
2. 回到「总入口」，例如输入 **给示例项目的解析器补一个空输入测试，跑过测试后交付**。总入口会给出归属和理由。候选较多时由你选择。可以继续发送其他想法，或问「哪些任务在等我」。改归属会取消原任务并重建，新任务保留原话和目标，已经产生的改动仍留在原工作区。
3. 点回执看任务树。用搜索定位节点，点节点查看原话、背景、执行记录、用量、信件和改动。也可在任务树手动新建根任务或子任务，明确厂商和是否写代码。开始后不能换厂商，同一家厂商的模型改动在下一回合生效。未指定模型和思考强度时先看项目默认，再跟随厂商。
4. 去「收件箱」处理选择、确认、议题和验收。议题可以一次拆成多个子任务。通知只需标为已读，不计入待答复数。插话排到下一回合。总入口、答复和插话都支持图片和文件，单个最大 20 MiB。
5. 验收信里核对改动、检查结果、验证方法和遗留问题。可以写明意见退回。代码任务可「通过并合入」或「通过但不合入」，后者还可在详情里合入。非代码任务选通过或退回。

| 常用操作 | 按键 |
| --- | --- |
| 从其他应用唤起总入口（客户端运行时，可在设置中改） | macOS 用 `⌘ Shift Space`，Linux 用 `Ctrl Shift Space` |
| 收件箱切换、选择、议题全选或取消全选 | `↑` / `↓` 或 `K` / `J`，`1`–`9`，`A` |
| 开始回复、离开输入、发送 | `R`，`Esc`，`⌘ Enter` 或 `Ctrl Enter` |
| 标记通知已读 | `Enter` |

字母键使用小写。默认同时执行 4 个任务，可设为 1–16。总入口单独运行。等待答复时可让出名额，已答复的任务优先续跑。中断后可在收件箱继续或放弃。原生提问与续接信同时存在时，直接回答原问题即可恢复，单点继续不会替你作答。

### 查看 Codex 的原生计划

在已经开始的 Codex 任务里，等当前回合结束，单独插话 `/plan`，不带附件或其他文字。原版适配器切换成功后，执行记录会显示「已进入计划模式」。再插话说明希望规划的工作。主会话和子代理的计划分开显示，也会随记录导出。

**计划模式仍是完全权限。** Codex 如果通过权限请求询问是否执行计划，iWork 会自动允许，随后 Codex 可以直接实施。只有厂商通过表单向你提问时，问题才进入收件箱。需要先讨论时，在任务中明确要求只给方案。合入目标分支仍按验收信处理。

## 代码和数据在哪里

项目页按当前仓库根目录显示已识别的 `AGENTS.md`、`REVIEW.md` 和 `.iwork/`。这里仅检查名称和类型，忽略符号链接。文件变更后可重新打开项目页查看。厂商自行决定如何加载仓库说明。

- 写代码的任务使用 `~/iWork/worktrees/<项目编号>/<任务编号>/` 和 `iwork/<任务编号>` 分支。根任务从创建时的提交出发，不带工作副本未提交的内容。同项目的子任务通过检查后依次合入父分支，跨项目的成果单独验收。
- 用户点合入后会重新检查。目标分支已前进时先同步到任务分支。工作副本有未提交的修改而无法合入时，先保存自己的修改，再处理新的验收信。冲突可退回任务解决。iWork 的合入流程不会推送远端。完全权限下，运行中的厂商仍可自行运行 Git。
- 取消会包括未结束的子任务。未合入的分支和工作区保留。移除项目只隐藏项目，重新添加带有原标记的仓库可恢复历史。删除历史前先导出需要的记录。删除不会清理仓库文件或厂商会话。
- 非代码任务和总入口分别使用 `~/iWork/tasks/`、`~/iWork/orchestrator/`。工作根可用 `IWORK_WORK_ROOT` 指定。macOS 数据在 `~/Library/Application Support/iWork/`，Linux 在 `$XDG_DATA_HOME/iwork/`（默认 `~/.local/share/iwork/`），可用 `IWORK_DATA_DIR` 指定。测试时为两个变量分别选用新的绝对路径，使用专门的仓库。
- 本机数据包括 `iwork.db`、附件、制品、备份和 `logs/` 下的客户端与后台日志。厂商自行保存会话和登录信息。运行任务时发送给厂商的材料遵循其自身的配置和服务规则。

## 备份和回退

升级前停下运行中的工作，关闭登录自启，退出客户端。查看数据目录中的 `run/daemon.status.json`，核对进程号和程序路径确属该实例，向该后台发送 `SIGTERM` 并等它退出。保留旧应用、完整数据目录与项目备份。不要在服务运行时替换数据库。

首次打开旧库前，程序会在 `backups/before-ade-*.db` 制作一致快照。旧项目对话变为根任务，未结束的回合生成续接信。旧私聊只读，原待办卡片和草稿不再有效。升级不会给历史任务批量创建工作区。

回退时先按上面步骤停机，另存新数据和未合入的代码，再恢复旧应用与升级前的完整数据目录。若只剩自动快照，先复制数据目录，在这份停机副本里将当前 `iwork.db`、`iwork.db-wal`、`iwork.db-shm` 一并移出，再把选定的升级前快照**复制**为 `iwork.db`。用旧应用指向恢复后的目录，核对最后一条历史。回退不能撤销仓库、远端或厂商侧的操作，升级后新记录不会进入旧库。

## 从源码构建

需要 rustup（仓库固定 Rust 1.99.1）、Node.js 24.15.0 与 npm、pnpm 12.18.0、Git、Bash、jq 和 Python 3。macOS 安装 Xcode 命令行工具，Linux 安装 [CI 中列出的 Tauri 系统库](.github/workflows/ci.yml)。在仓库根目录运行下列命令。

```sh
cd client
pnpm install --frozen-lockfile
pnpm typecheck
pnpm test
pnpm tauri build
cd ..
```

macOS 产物为 `target/release/dist/unsigned/iWork.app`。Linux 为 `target/release/dist/linux/iwork/`，在装有 `dpkg-dev` 和 `desktop-file-utils` 的 Debian 系统上可再运行 `python3 scripts/package-linux.py` 生成同目录的安装包。测试和发布统一走 `client/scripts/tauri.ts`，只复制 Tauri 中间产物会缺少后台和运行时。

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --no-fail-fast
cargo deny check
scripts/check-deps.sh
scripts/check-domain-terms.sh
scripts/check-no-tcp.sh
scripts/check-no-dev-trust.sh --graph-only
```

更多检查见 [CI](.github/workflows/ci.yml)。重测试串行进行，macOS 用 `lockf /tmp/iwork-heavy-test.lock` 包裹单个重命令，脚本内部已加锁时不重复加锁。安装包界面测试和故障演练见 [packaged](client/tests/packaged/)。

[需求](docs/requirements/iwork-ade.md) · [设计](docs/design/ade.md) · [决定记录](docs/decisions/) · [开发约定](AGENTS.md)
