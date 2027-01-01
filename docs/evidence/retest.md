# 第九轮历史复测（4b417248）

**第九轮仍未达到发布条件。** 提交 `4b4172481ae093edc6162e0dccc770ca5c185864`，Git 树 `f49f41f58e9a9c9b8ea1df7e05e68dc51ed3bdd5`。下文短路径从 `target/delivery19/evidence/retest/` 起算。`checks/candidate.json` 绑定包、代码和改动范围。第八和第九轮的逐项结果可用 `git show f3566843:docs/acceptance.md` 查看。[当前候选记录](round10.md)另列。下文的测试数量不跨版本相加。

| 文件 | 字节数 | SHA-256 |
| --- | --- | --- |
| `iWork-0.1.0-macos-arm64.zip` | 71,164,567 | `c616ccea3db4417927c6c2468d28489536ca695b76195e310e94140c06eaaa2e` |
| `iwork_0.1.0_arm64.deb` | 46,562,972 | `9162e8880810b55ff2883ee2b8c9f73f63a1a14f75a8798bc5917a6b9e970baf` |

## 空闲问卷的拒答

独立验收在上一版复现两次。为区分 iWork 与厂商能力，另外直接启动包内未经修改的 codex-acp 2.18.0，使用真实 Codex 0.180.0。在前台空闲时写回原始 `decline`，约 30 秒没有新回合。再次追问得到未知。接受答案的对照组在 113 毫秒后报告运行中，准确复述 DUSK-852。两轮适配器入口的文件散列相同，见 `checks/async17.mjs`、`checks/async17.jsonl` 和 `probe18/status`。这个对照保留旧提交号，不能算作新版 UI 验收。

修改只在 iWork 适配层。原生应答同一请求只写一次。若异步拒答没有唤醒会话，iWork 等主会话、原生表单、子代理和后台工作都正常结束，再在原会话补充一条带问题与拒答动作的系统消息。没有更改任何第三方软件。取消、运行中回复、同步提问、接受答案均不触发这条补充。见[决定 0035](../decisions/0035-idle-decline.md)。

| 验证 | 程序与界面证据 | 观察结果 |
| --- | --- | --- |
| 先复现后修复 | `checks/decline-red18`、`checks/decline-checked18`，`i5_r6_idle_declines_resume_once_with_original_questions_after_flush` | 新断言在空实现上失败。补全处理后检查通过，两张拒答合成一次续接，旧空闲状态不再关闭新回合 |
| 误触发保护 | `i5_r6_decline_respects_background_and_cancellation`、`r6_never_reprompt_for_a_sync_or_running_reply_or_a_failed_turn` | 后台未结束不继续，取消与回合失败不发，正在运行与同步问题不重复 |
| 相同输入直接复验 | `independent/upgrade18/checks-native.json`，125、128、138、141、151、154 | 两次明确拒答，原任务均识别用户选择。无再次提问或只收到系统提醒的情况。正常输入准确复述 GOLD-967 |
| 等名额时中断 | `independent/upgrade18/checks-queue.json`、`verify-queued.log`，248–292、514–543 | 两份已答问卷在界面等待执行时结束后台。续接后拒答未选择任何候选，另一份双题中的牛皮、月牙、LAYER-716、MOON-239 都保留。另有一项后排工作，三项命令均各执行一次 |

## 两平台安装与宿主

- macOS 从受测 ZIP 解压到另一目录，逐文件比较，核对客户端和后台双向身份。`mac/zip18` 与 `mac/package18` 记录清单形态。使用 Apple 芯片的本机构建，未附开发者证书签名和公证。
- `mac/direct18clean.run` 和 `mac/direct18upgrade.run` 直接运行未加测试标记的解压应用。先打开空目录，再在另一隔离主目录运行基线，正常停机，换成新包复用数据，重开多次。升级前的 2 条初始化事件与自动备份和新库前缀逐列一致。日志中记录同一 Unix socket 的两端、监听检查、进程复用和停机。
- Ubuntu 虚拟机从 `git archive` 重建索引，`linux/tree18` 与上述 Git 树相同。`linux/deb18.log` 校验 10,108 个文件。`linux/linux18/install.log` 核对升级、安装目录和另解出的包一致。`linux/clean-deb18.log` 在专用客体移除已核验的测试版，再按说明安装本地包。`linux/clean-install18.jsonl` 在 X11 使用桌面入口打开空目录两次和旧库两次。后两次都是 2 项任务、28 条事件、1 份备份和 1 次迁移，原 15 条与新库前缀、备份一致。`linux/startup18.jsonl` 记录设置启用、systemd 实际启动、关闭与重连，结束时无单元或后台残留。

## 额外桌面与故障测试

以下专用宿主沿用[第八轮的界面与隔离方法](desktop.md#方法和可信边界)。每个目录包含 `commit`、`hashes.json`、`steps.tsv`、`rendered.jsonl`、`integrity.json` 和截图。下面统计的事件只对应各自的合成库。

| 宿主 | 证据 | 复测 |
| --- | --- | --- |
| `recover18` | `run`、`faults.jsonl`、`interruptions.json` | 原生问卷送达前后和消息队列的两次中断。保留原题，核对 BELL-7482、山茶、WING-9143 和 LEAF-2107。两次交付通过并合入，2 个任务完成，118 条事件。两条有文件回执的测试命令各出现一次 |
| `resume18` | `migrate.run`、`model.run`、`idempotent.run`、`upgrade/resume18-rollback` | 旧库摘要续接、切换同厂商模型、退回、再次提交并合入。2 个任务完成，94 条事件。再次启动投影摘要相同。旧程序从回退副本重新打开，15 条原业务事件一致 |
| `alive18` | `lifecycle.jsonl`、`history2.run`、`history-unmerged-after.json` | 关闭窗口、客户端退出后后台继续，退出时进入验收状态，新客户端重连原后台 28128 并完成合入。再对已合入和保留分支的情况分别删除历史，验证工作与项目。75 条事件 |
| `blank18` | `integrity.json`、`independent/upgrade18/checks-blank.json` | 独立空目录首启和项目操作，279 个界面步骤含关闭，96 条事件 |

## 桌面系统集成

- `linux/file18c/native.jsonl` 先切换到外部应用，按全局快捷键，核对焦点和 O8-CROSS-APP-629。通过系统保存框导出。`files.jsonl` 和截图覆盖文件选择、拖放、文本与两种图片粘贴、文件夹初始化。20,971,520 字节逐字节与散列一致，20,971,521 字节拒绝。`linux/file18paste/files.jsonl` 用 16 份不同的图片重复核对内容与移除。
- `linux/notice18.bus` 与 `linux/notice18.dunst` 记录通知总线和接收端。`linux/notice18/notice-check.jsonl` 记录点击后标题中待处理数从 4 降到 0，核对了 5 张截图。
- 首次运行原生脚本时预检仍固定为旧树，脚本在启动产品前退出。修正预检期望的树后，`linux/file18.log` 在 GTK 选择路径输入比对时超时。`linux/file18b.log` 记录 AT-SPI 未应答。高负载下未能确定责任方。`linux/file18c.log` 在同一包、同一检查脚本和新目录完整跑通，未略去原有断言。三份 `hashes.json` 均与安装内容一致。

## 厂商运行边界

`probe18/status` 校验两个随包适配器入口与锁定安装相同。`probe18/codex` 和 `probe18/codex_form` 为真实 Codex 会话与提问。`probe18/claude` 记录 Claude Code 2.1.358 已安装，厂商执行返回未登录。没有借用认证文件，未把这个故障分支算为登录后的验证。`independent/upgrade18/four-way.json` 的工具差异仍不能满足 V-3，详见[对照说明](../decisions/0020-vendor-parity.md)。

## 独立验收范围

`f3566843` 中的第九轮验收表列出 48 条需求、16 条最终条件、8 条产品意图、12 条保留项及范围核对。`independent/upgrade18/round9.md` 由未参与开发的另一位 Agent 单独编写。独立执行了旧库迁移、十议题拆分与回收、同一行冲突、问卷、子代理、后台任务和其他界面流程。部分测试由实施方执行，独立验收方检查相同提交的原始资料。`current-version.tsv` 逐条标识来源。

编号中 44 项通过。I-5 的拒答、双信和同信争用均有回执。R-6 在计划模式和定时方面仍缺完整证明。R-5 和 V-2 因 Claude 没有登录而受阻。V-3 的终端能力差异仍能复现。最终条件中 9 项通过，2 项部分通过，1 项受阻，4 项未达。

`supplement-race.json` 和 `supplement-interruptions.json` 分别是双窗口和三次中断的复核。独立验收者在三次强制结束和恢复的前后都从前台操作。双客户端另由实施方操作，验收者独立核对界面步骤回执、服务端冲突和合并版本。没有修改测试数据库来制造这些状态。

## 迁移、故障注入和双客户端

`upgrade18/` 是独立验收者操作的升级宿主。前 1,999 步由其控制，第 2,000 步关闭。核验 `upgrade18/integrity.json` 中 2,649 条事件和 68 个任务，含迁入的两项。68 项包含所有层级和已完成项。共完成 51、取消 11、等待 5、出错 1。最后一项是刻意保留的失败路径。执行完整性检查和外键检查后，在旧程序中重新打开回退副本，核对备份与 15 条原始事件。见 `upgrade/upgrade18-pre` 和 `upgrade/upgrade18-rollback`。

以 `upgrade18/faults.jsonl` 中的进程号、时刻和 `interruptions.json` 的持久化事件对照。时间取外部观察，包含轮询误差。

| 次数 | 原后台 | 重启后 | 就绪毫秒 | 终止前最后写入的状态 |
| --- | --- | --- | --- | --- |
| 1 | 97330 | 22829 | 726 | blocked × 1、completed × 1、review_ready × 3、active × 3、queued × 1 |
| 2 | 22829 | 15813 | 581 | blocked × 8、completed × 48、cancelled × 6、validating × 1、queued × 1 |
| 3 | 15813 | 32567 | 648 | blocked × 5、completed × 50、cancelled × 10、cancelling × 1、failed × 1 |

三次快照合计出现九类状态。第一次的两份卷在界面显示排队，持久化任务仍为 `active` 并带有原生表单。另一个队尾的任务是 `queued`，序号 136，有一条待处理输入。第二次时 2464 正在检查。第三次的 2592 处于取消中，重启后 2596 已取消。只按具体案例记录，未把所有中断时序都视作已经穷尽。

**普通双信和强制重启。** `letters18/pair.run`、`inputs.json` 和 `interruptions.json` 记录一个执行名额被占用时，在收件箱对同一任务的两封确认信分别同意和不同意，附 SPIN-5814 和 HOPE-2076。两份回执仍在等待时强制结束后台。重连后两条输入的编号、次序、文字和角色均与发出时一致。两项交付分别核对文件再合入。

**相反答复和重复合入。** 重开同一专用后台，在两个实际客户端打开同一封信。用短暂暂停后台的方式，使两边同时完成界面点击，再恢复处理。两次点击均在暂停区间内。只在专用宿主中注入故障。

| 操作 | 记录 | 暂停毫秒 | 点击间隔毫秒 | 报错窗口和截图号 |
| --- | --- | --- | --- | --- |
| 同信相反答复 | race.jsonl | 418.26 | 134.38 | left/7 |
| 同一验收合入 | land.jsonl | 448.97 | 50.33 | left/21 |

`letters18/left/` 与 `right/` 的界面都只看到有效回答“不同意 CONE-4291”。另一份“同意 LEAF-7128”没有被投递。验收时两边同时点通过，目标分支只多一次合并。`conflicts.json` 两次均返回冲突码 4，两个失败操作都有可见提示。`proof.json` 核对 3 条执行命令各出现一次、7 封已答信和 3 次合入。最后共 3 个已完成任务和 152 条连续事件，仓库完整且无未提交内容。

## 并发开发和一次返修

`client/tests/packaged/load.py` 从桌面建两个不同的本地仓库，用真实 Codex 各开发一组文本处理函数。检查中有同步等待，保证工作区和真实进程同时存在。表中同时运行取 `load18/four.summary`、`sixteen.summary`，`.jsonl` 为逐次采样。内存单位 MiB，各组为各自 RSS 峰值。适配器为进程组总计。WebKit 的独立进程和共享页未精算。受同步等待和同机负载影响，这一项只能证明并发、排队和交付行为。

| 上限 | 任务数 | 同时运行 | 采样点 | 见到排队 | 客户端 | 后台 | 适配器 | 厂商 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 4 | 5 | 4 | 119 | 32 | 126.2 | 16.2 | 307.7 | 1185.9 |
| 16 | 17 | 16 | 149 | 32 | 40.6 | 20.8 | 944.7 | 3998.8 |

- 逐项检查工作区与差异，从收件箱点通过。两次首批各形成 5 和 17 个合并提交。`four.land`、`sixteen.land` 逐项保存界面操作编号、受审版本、前后版本。内置 `verify.py` 全部通过。
- `checks/cases-extra18.py` 用固定种子每个文件追加 2,011 条输入。`extra.run` 记录第一处失败。保留全部原判据继续枚举，`extra.details.json` 记录 44,242 个组合中有 1,394 处不符，全部来自 `TextMetrics16/clean_08.py`。需求中数字和大写的范围有歧义，独立检查限定为 ASCII，生成的 Python 代码使用 `isdigit` 和 `isupper`，因此将 `９A` 也拆成两段。它是试验项目的产物。
- 继续在原界面新建第 23 项工作，明确 ASCII 边界。脚本初次读取项目下拉选项的字段数有误，停在新建窗口。修正后从该处继续。步骤 271 创建、275 展示结果、276 同意合入。`follow.diff` 仅改该函数。`checks/cases-replay18.py` 核对 Git 双亲、原有文件、仓库完整性和完全相同的输入摘要，`extra.final.json` 为 44,242 次全部一致。
- 关闭后核验 `load18/integrity.json`。共 23 项已完成，1,171 条连续事件，外键和完整性正常。这里的 23 项计入短时压力试验，没有计入[连续运行](performance.md#两次连续运行的原始记录)。

## 同一提交的工程检查

`checks/tests.json` 从各日志中的运行器结果逐组汇总。独立试验和不同构建的用例有重叠，未合算一个通过总量。

| 检查项 | macOS，目录 `mac/` | Ubuntu，目录 `linux/` |
| --- | --- | --- |
| 工作区 `cargo test --locked --workspace --no-fail-fast` | 617 通过、2 项另跑，`mac-18-full` | 581 通过、2 项另跑，`test18` |
| 上述两项耗时和队列压力 | 各 1 通过，`mac-18-timing` 和 `mac-18-pressure` | 各 1 通过，`timing18` 和 `pressure18` |
| 后台的开发模式进程测试 | 39 通过，`mac-18-process` | 35 通过，`proc18` |
| 客户端核心开发模式 | 首次失败，重跑 31 通过、1 项另测，`mac-18-client-retry` | 31 通过、1 项另测，`client18` |
| 前端 | 23 文件，302 项通过，`ui18`、`type18` | 23 文件，302 项通过，`ui18.log`、`ts18.log` |
| Clippy 和依赖方向 | `mac-18-clippy`、`mac-18-devclippy`、`lint18` | `clippy18`、`deps18`、`deps-test18` |

首次 `mac-18-client` 的 `slow_spawn_returns_at_deadline_and_is_reused` 在 `crates/iwork-client-core/tests/launcher.rs` 第 147 行连接模拟后台超时。尚未设置 2,500 毫秒模拟延迟。保留首次总记录 `checks18` 的失败状态。并发负载回落后同套命令及其原断言重跑通过，单独连续复跑 3 次均通过，见 `client18-retry.meta` 与 `mac-18-client-focus`。不能据此排除偶发超时。

`mac/lint18`、`mac/mac-18-protocol` 与 `mac/mac-18-contract` 记录格式、用词、依赖方向、协议、许可和来源检查。`checks/oldscan18.json` 限于扫描到的生产源文件。`linux/smoke18` 两组基准都实际运行。`linux/static18` 记录客体的格式检查、发布依赖图和运行边界自检。`linux/peer18` 的双向异用户拒绝测试通过。清理时客体内的 `pkill` 对两个进程报权限不足，复核时这两个进程均已不存在。

本轮执行的是本机和专用虚拟机检查。远端写入预检失败和首次旧版测试在默认路径短暂生成运行文件的处理见[工程记录](engineering.md)。GitHub Actions 没有本次提交的通过证明。

## 优化构建与内部基准

| 操作系统 | 日志 | 客户端核心重连耗时 |
| --- | --- | --- |
| macOS | `mac/reopen18` | 10.905ms |
| Ubuntu | `linux/reopen18` | 59.312858ms |

`perf-test` 优化构建的 `reconnect_within_1s` 各自单独运行。只测已经启动的后台与核心库之间重新建立连接。完整应用至文字可见另列。

`mac/bench-recheck18` 保存批次负载。`mac/adebench18` 用合成样本分别测量查询一页历史、从答复到分配名额。下表时间单位为微秒。

| 项目 | 并行数 | 样本数 | 中位数 | P95 | P99 |
| --- | --- | --- | --- | --- | --- |
| history_page | 0 | 1001 | 66 | 71 | 111 |
| reply_to_slots | 4 | 100 | 179 | 187 | 194 |
| reply_to_slots | 16 | 100 | 335 | 338 | 340 |

`mac/durable18` 对 4、16 和 500 项任务分别重新打开，逐组检查 2,000 个命令与相应的记录。`mac/transitions18` 和 `mac/property18` 将状态转换和断线续传的属性测试分别扩展到 10,000 和 2,000 例。`mac/ipcbench18` 保存传输计时。`mac/drills18` 另行演练升级与回退。上述内部数字无法证明端到端性能达标。

## 同版启动和按键可见时间

下表单位为毫秒。用 `checks/ready18.py` 独立启动应用包内的后台，核对二进制、Ready 状态和进程编号，正常停止后再检查完整性。`mac/ready18.jsonl`、`linux/ready18.jsonl` 各 40 次。这一项在采样范围内满足 1 秒目标。

| 系统 | 数据目录 | 次数 | P50 | P95 | 最大 |
| --- | --- | --- | --- | --- | --- |
| macOS | 首次 | 20 | 203.98 | 416.63 | 839.62 |
| macOS | 同库重启 | 20 | 167.01 | 270.91 | 359.02 |
| Ubuntu | 首次 | 20 | 194.16 | 350.06 | 355.83 |
| Ubuntu | 同库重启 | 20 | 199.89 | 358.41 | 376.33 |

整个应用重开时延仍超标。Ubuntu 上 3 轮各启动 4 次。`linux/direct18.jsonl` 从启动到桌面成功输入并读到文字，后台已运行的 9 次中位数 1834.10，最大 2861.02。macOS 的 `mac/direct18clean.run` 只测到 UDS 两端连接，首次约 4.74 秒，重开三次约 1.09、0.66、0.86 秒。升级重载下另有更慢记录。两个指标都不能单独代表完整的交互体验。

`linux/pixels18.jsonl`、`linux/pixels18d.jsonl` 与同名截图目录使用真实桌面输入事件。按键起点和字符显示终点定义见[采样说明](performance.md#从按键到字符显示)。后者读取与前一轮相同的 500 节点、十万条记录合成库的独立副本，客户端和后台均核对为本次二进制。两处各 100 次输入和 100 次退格。

| 位置 | 样本 | P50 | P95 | P99 | 最大 | 超过 50 ms |
| --- | --- | --- | --- | --- | --- | --- |
| 总入口 | 200 | 33.09 | 65.94 | 138.61 | 273.81 | 35 |
| 十万条记录详情 | 200 | 35.38 | 70.34 | 107.46 | 221.81 | 34 |

上述按键样本在没有并发厂商任务的虚拟桌面上，P95 仍高于日常 50 毫秒目标。宿主同时在做其他验收，软件绘制和调度都影响时间。第八轮同端测量较快，未用之前较快的数值抵消这轮结果。不能据此判断哪个组件导致波动。未能证明最重视图、流式到可见和答复恢复的全部门槛。
