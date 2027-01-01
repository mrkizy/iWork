# 工程与安装复核

第八轮产品提交 `1e3bef6378c1a5f58fe0fa37cefffbb40be9866f`，Git 树 `92cd6dbc7ad0d2f3c4c6bc44be6d01b11e946480`。根目录收到的需求与[仓库副本](../requirements/iwork-ade.md)逐字节一致，SHA-256 为 `304eb2acffc34e65409749194e943df543bad1544af63b5145dab06401bce0d7`。源代码在 `ade-task-first`，本页只列该提交的结果。交付目录中两个包来自后续修复，散列与复测见[第九轮](retest.md)。短路径从 `target/delivery/evidence/` 起算。

## 运行环境与限制

- macOS 27.2、Apple M1、8 核、16 GB。Rust 按仓库固定到 1.99.1，Node.js 24.15.0，pnpm 12.18.0。只用自己的测试项目和数据副本。重测试由 `lockf /tmp/iwork-heavy-test.lock` 串行化。完整命令入口见[使用说明](../../README.md#从源码构建)与[工作流](../../.github/workflows/ci.yml)。
- 独立的 Ubuntu 24.04 arm64 虚拟机，2 个虚拟 CPU、约 2.4 GiB 内存、6 GiB 交换区，无宿主目录挂载。将 `git archive` 通过标准输入传入专用目录，重新计算 Git 树并比较，核对工作区无未记录修改。只在此临时系统安装和注册服务，没有复制 macOS 厂商登录材料。宿主与客体时钟有偏差，耗时用各自内部的单调时钟。跨平台日期只用于定位。
- 真实厂商调用在 macOS，Linux 独立检查编译、打包、系统集成、故障和图形表现。两台运行环境也不能替代 GitHub 的 macOS 和 Linux 作业。`checks/ext17.json` 保留版本、是否登录、候选分支预推送退出状态，未记录账户名或认证内容。
- 当前用户默认位置没有用作业务测试库。唯一偏差是第一次运行原始旧版程序时，其 macOS 通信路径忽略了 `IWORK_DATA_DIR`。旧版在此前不存在的默认运行目录创建了 socket、锁和状态文件。发现后核对程序映像、数据库打开路径、专用日志位置与 PID，只停止该次测试进程，核对它已经退出、通信端点不可连接且锁已释放。再核对文件时间和目录中仅有三个新文件，整体移回专用测试区，确认默认路径恢复为不存在。没有在该位置创建业务数据库。后续实包升级使用完全独立的 `HOME`。

## 可复算的检查结果

| 套件 | macOS arm64 | Ubuntu arm64 |
| --- | --- | --- |
| Rust 全工作区 | 614 通过，2 另跑 · `mac-17-full` | 578 通过，2 另跑 · `test17` |
| 后台真实进程，启用开发特性 | 39 通过 · `mac-17-process` | 35 通过 · `proc17` |
| 客户端核心，启用开发特性 | 31 通过，1 另跑 · `mac-17-client` | 31 通过，1 另跑 · `client17` |
| 流式增量计时 | 1 通过 · `mac-17-timing` | 1 通过 · `timing17` |
| 队列计时 | 1 通过 · `mac-17-pressure` | 1 通过 · `pressure17` |
| 优化构建重开 | 1 通过 · `reopen17` | 1 通过 · `reopen17` |
| 不同用户双向拒绝 | 仅 Linux | 1 通过 · `peer17` |
| 网页层 Vitest | 302 通过 · `ui17` | 302 通过 · `ui17.log` |
| 窗口测量的自检 | 3 通过 · `citests17` | 3 通过 · `adebench17` |

完整工作区和定向套件有重叠，不相加。工作区默认跳过的耗时测量单独点名运行。`checks/tests.json` 列出每次运行的用例计数、失败和延后数量，原日志保留在 `mac/` 和 `linux/`。命令失败、没有发现测试与没有失败是三种不同情况。

| 检查 | 可定位证据 | 判读方法 |
| --- | --- | --- |
| 格式、依赖方向、领域用词和通信 | `mac/lint17`、`linux/deps17`、`linux/deps-test17` | `cargo fmt --all --check`、`check-deps.sh`、`check-no-tcp.sh`、`check-domain-terms.sh`，含非法依赖和网络命中阳性对照 |
| 协议及新旧客户端边界 | `mac/mac-17-protocol`、`mac/mac-17-contract` | 重新运行仅增登记。契约文件无差异，差异日志为空是预期行为 |
| 代码静态检查 | `mac/mac-17-clippy`、`mac/mac-17-devclippy`、`linux/clippy17` | 全工作区、全部目标、警告视为错误。另核对后台和客户端开发功能 |
| 前端及桌面运行 | `mac/ui17`、`mac/type17`、`linux/ui17.log`、`linux/ts17.log`、`mac/smoke17mac` | 锁文件安装，生成协议，TypeScript 类型检查，组件和脚本测试。真实发布版的首屏、导航和初始化另测 |
| 属性和故障 | `mac/transitions17`、`mac/property17`、`mac/mac-17-full`、`linux/test17` | `lifecycle_rejects_unlisted_transitions_and_always_explains_blocking`，9 个状态和 11 种动作，另用 10,000 组属性输入。订阅断线恢复 2,000 组。存储 `kill_during_commits_never_loses_acknowledged_commands` 每轮全套含 200 次子进程崩溃。真实应用强杀见[桌面记录](desktop.md) |
| 对端、开发开关和安装完整性 | `mac/cert17`、`mac/drills17`、`linux/peer17`、`linux/trust17` | macOS 临时测试证书验证签名形态，产物和发布进程拒绝开发模式。Linux 专用第二个用户的连接被拒 |
| 输入健壮性 | `linux/fuzz17-frame_decode` 1,905,872 次、`linux/fuzz17-connection_prehello` 352,782 次、`linux/fuzz17-connection_established` 277,633 次 | 帧解码、握手前和已建连三个模糊测试入口，按 CI 的单入口 60 秒规模。测试时长不能用来断言不存在缺陷 |
| 基准是否真正执行 | `linux/smoke17`、`mac/invalid17`、`mac/lint17` | 两个已登记基准运行主体。故意让慢消费者的对照失效，确认输出 INVALID 且不伪报延迟 |
| 旧能力清理 | `checks/oldscan17.json`、`checks/audit-clean.py` | 跟踪 220 个生产源文件。18 个命中包括旧版解码和停用路由 7 个、厂商完全权限选项 1 个、Git 术语 10 个。两个原始建表迁移的 Git 对象与回退标签相同。无意外命中，全文查找只能作代码与 UI 复核的补充 |

### 首次失败和复跑

- 当前提交在 Ubuntu 第一次跑真实进程套件时 32 通过、3 失败。三个 `install::cooldown` 用例在 [install.rs 第 667 行](../../crates/iwork-daemon/tests/process/install.rs#L667)未满足计时前提。测试必须在 15 秒冷却到期前至少 5 秒完成安装及放行，实际耗时按日志顺序为 17,994、55,275、42,853 毫秒。同期宿主在运行 16 路 Codex，存在资源竞争。首次日志保留为 `linux/proc17-first`。保留全部断言、源码和两线程设置，重跑全部 35 项通过。一次成功复跑不能证明高负载下稳定。
- 较早的 `a65fc54c` 在 macOS 也发生过两次冷却断言失败。`previous16/mac/mac-16-process` 指向第 678 行，缺少冷却生效时的日志行，和这次的前提断言不同。单独重跑与该套件完整重跑均通过。`mac-16-process-2`、`mac-16-test-client_launch-2`、`mac-16-test-standby-2` 可查。`1e3bef63` 在 macOS 的首次 39 项全部通过。
- Linux 首轮检查开发信任开关时，临时工程自定义了 `CARGO_TARGET_DIR`，既有脚本固定读取相对路径 `target/release`，阳性对照找不到产物，按预期拒绝继续。`linux/trust17-first` 保留错误。将隔离检出的 `target` 指向实际构建目录后，原检查识别出开发开关，再检查发布产物和已安装程序，三步全过。CI 使用默认输出位置。
- `linux/peer17` 的跨用户测试已验证两个方向的身份拒绝。清理进程时 `pkill` 还报告两个 PID 权限不足，复查这两个 PID 和临时第二用户已无进程。

另跑 `git diff --check before-ade-20261231 1e3bef63` 时，额外空白检查指出 ADE 表结构 SQL 文件末尾 1 个空行、两份早期 ACP 原始输出各 1 处行尾空格、Node 随附许可文本中 1 处空格后接制表符。保留受测版本与上游原文，不将这条附加检查列为通过。

## 第八轮历史构建和安装

| 历史包名，仅用于核对原记录 | 字节数 | SHA-256 |
| --- | --- | --- |
| `iWork-0.1.0-macos-arm64.zip` | 75,979,694 | `d1d7b5ead2992b093c439c6da5f8d908c20cd9030a436c9fa08953f2b5d028b3` |
| `iwork_0.1.0_arm64.deb` | 46,561,048 | `83084745711638db493a65193c92c643228cad49f2eff571df94a67585d2eeac` |

- macOS 交付清单校验形态，未做 Apple 开发者签名或公证。临时证书仅检验另一种构建形态，不作为发布证书。ZIP 解包后用 `diff -qr` 比对整目录，`check-install` 核对双向身份。`mac/zip17`、`mac/package17`、`checks/candidate.json`。
- 直接启动原始客户端时不注入 XCTest。`mac/direct17clean.run` 在空主目录启动。`mac/direct17upgrade.run` 先用 `c25ae20` 构建的旧应用创建 v2 库，重复打开复用进程。停机后整体换成新应用，v3 只生成 1 份备份，逐行比较旧 2 条初始化事件，随后再停机重开。每次连接用 `lsof` 核对同一条 Unix socket，未在客户端和后台发现互联网套接字。进程退出后保留的 socket 文件返回拒绝连接，重新拉起成功。该场景与含旧业务的 15 事件副本分别测试。
- `previous16/mac/direct16upgrade.run` 记录第一次旧版端点问题。`previous16/mac/direct16upgrade2.run` 对应隔离主目录后，测试脚本用空格切分含 `Application Support` 的路径，漏判已连接。修正为对照整行末尾的完整路径和另一端的 socket 设备号。`previous16/checks/bundle-drill16.py` 是当时的复跑脚本。`previous16/mac/direct16upgrade3.run` 保留修正后的成功记录，本次另从 `checks/bundle-drill17.py` 重新执行。成功与失败的原始运行都保留。
- Ubuntu 用 `dpkg-deb` 构建并核对 10,108 个文件，桌面入口通过 `desktop-file-validate`。`linux/linux17/install.log` 和 `linux/deb17.log` 保留安装、升级、解出到另一空目录的比较和双向身份校验。`dpkg-shlibdeps` 对分析位置、系统库重定向及可能不需要的链接库有提示。系统级升级从先前的 ADE 测试包覆盖，旧业务迁移另通过专用旧库副本测试。

### Ubuntu 全新重装和桌面入口

1. `linux/clean-deb17.log` 记录第一次尝试。先逐文件核对是本次安装的测试包，再在该临时系统移除包，确认程序、菜单项和图标都不存在。给 `apt-get` 额外传入 `--no-download` 后，出现本地路径内部错误。退出处理用原包恢复。第二遍再从已验证状态开始，按使用说明的本地相对路径交给 `apt install`，明确拒绝删除其他包。实际新增 1 个包，升级、删除各 0 个。逐文件比较、`dpkg -V` 和菜单项验证通过。见 `checks/clean-deb17b.sh` 与 `linux/clean-deb17b.log`。
2. `checks/clean-open17c.py` 用 GIO 启动已安装的桌面项。空目录与旧库各两次，检查窗口与程序路径、输入 `n` 并清空、关窗后后台仍在、正常停机和库完整性。空目录 0 项任务、3 条事件、无备份。合成旧库来自旧提交的测试仓库副本。两次均为 2 项任务、28 条事件、1 份备份、1 次迁移，原 15 条事件与备份和升级后前缀一致。`linux/clean-install17c.jsonl` 和同名目录四张截图可查。Linux 没有把 macOS 测试仓库路径映射到自己的项目，旧路径不可用的标志是预期的。
3. 前两次执行桌面入口检查在停机校验中发现 WAL 旁文件。`linux/clean-install17.jsonl`、`clean-install17.wal`、`clean-install17-ro.log` 保留第一次结果，带日志只读复查的迁移、历史、备份与完整性均一致。`clean-install17b.jsonl` 和 `clean-install17b.wal` 记录将校验移到子进程后的第二次结果。调用校验前没有 WAL，调用后产生空 WAL。最终每次都先断言原件停机后没有 WAL，再对数据库与备份逐字节核对副本，在副本上运行原校验，最后再次断言原件无 WAL。两次旧库校验都在副本上观察到大小为零的 WAL。没有删日志、改写数据表或修复库。
4. `linux/startup17.jsonl` 和 `checks/startup-guest17.py` 测登录自启。用专用桌面用户在设置里开启，核对单元已启用。关闭客户端后使用该用户的 systemd 启动流程，第二次打开复用相同的 PID。再从设置禁用后自动重连，最终服务未注册，没有残余后台。这个检查没有模拟整机注销和重新登录。

## 依赖、原版适配器与账户

Rust 的 `cargo deny check` 结果在 `mac/lint17`，包括公告、禁用项、许可和来源。另按两个目标收集 `licenses/rust-metadata.tsv` 共 466 个外部包名和版本，含构建与测试。`licenses/client-production.tsv` 列网页层 68 个生产依赖，`client-all.tsv` 含工具共 220 个。`licenses/adapters.tsv` 是运行时锁文件和实际生产目录对应的 125 个包。前端和运行时分别计算，同名版本可能重复。`licenses/release.json` 记录锁文件、Node、上游许可和散列。`texts/` 保存本地随包文本，`upstream/` 保存补充来源。

- `@openai/codex` 0.180.0 和 `standardwebhooks` 1.3.0 的包根没有独立许可文件。前者声明 Apache-2.0，对照[同版上游](https://github.com/openai/codex/blob/rust-v0.180.0/LICENSE)。后者的 npm 元数据声明 MIT，[上游仓库根文件](https://github.com/standard-webhooks/standard-webhooks/blob/daee8284cfe9d4e435ec17e3e68a8f30084d6aaf/LICENSE)是 Apache-2.0，两者都保留，未推断 JS 包的额外授权。`@bufbuild/protobuf` 的 BSD 说明取自发布的 `varint.js`，并保留[上游许可](https://github.com/bufbuild/protobuf-es/blob/b3b232f7f466eda27c66e8f63c82f930578b6cc6/LICENSE)。这些是依赖清单核对，不能证明任何再分发用途均已获得授权。
- `probe17/status` 逐字节比较应用包和锁定安装中的两个适配器入口。Codex 真实新建、续接、取消和问卷见 `probe17/codex`、`probe17/codex_form`。Claude 只有安装、状态、会话建连及登录失败记录。认证沿用 CLI 自己的流程。参见 [Claude Code 使用条款说明](https://code.claude.com/docs/en/legal-and-compliance)和[终端一致性结论](../decisions/0020-vendor-parity.md)。
- `probe17/collision.status` 与 `collision.output` 为同名 MCP 的负向测试。只在该用例使用一个临时的配置目录，内有占名的 `iwork`，无认证数据。工具连接被拒，配置文件前后 SHA-256 相同。该测试不用于证明终端能力一致。
