# iWork ADE 验收记录

**验收未通过，未合入或推送 main。** 第十轮的 macOS 和 Ubuntu 安装包均来自 `ade-task-first` 的 `ac953c468ec0568a087c25b7ca05db2d8f0c8a49`。后续提交只整理验收材料。`main` 和回退标签 `before-ade-20261231` 仍落在 `c25ae20fa3606bcb0aac762d741da4da806e705e`。

依据[唯一需求原件](requirements/iwork-ade.md)及其中点名的[保留条款](requirements/iwork-requirements.md)。[交付说明](delivery.md)含安装和回退步骤。[第十轮复测](evidence/round10.md)列出包摘要、变更、故障注入、工程检查、性能原始数据和失败原因。

| 范围 | 合计 | 通过 | 部分 | 受阻 | 未通过 |
| --- | --- | --- | --- | --- | --- |
| 编号需求 | 48 | 44 | 0 | 2 | 2 |
| 最终验收 | 16 | 11 | 0 | 2 | 3 |
| 产品意图 | 8 | 3 | 1 | 2 | 2 |
| 旧基线保留项 | 12 | 10 | 1 | 0 | 1 |

各组单独统计。“部分”表示覆盖不足，“受阻”表示缺外部条件，“未通过”表示观察到差异、超限或本轮没有达到指定条件。只有整组全部通过才能发布。

## 五项仍缺的最终条件

- **功能 4，双厂商子任务。** Claude Code 2.1.358 未登录。安装检测、不可用提示和重检可以测试。实际运行、完整权限与在同一根任务内和 Codex 各交付一个子任务仍缺有效登录。详见 `probe19/claude` 和 `checks/ext19.json`。
- **数据 4，同版本运行八小时。** 在本轮版本完成 22 项真实开发任务，另外做了十议题拆分和回流。持续时长未达要求。两份历史长测来自其他提交，另列于下。
- **数据 5，性能。** 在 Ubuntu 上 500 节点缩放的两轮 P95 分别为 61 和 42 ms，另用同版全新样本复测为 49 ms，门槛为 16.7 ms。空闲客户端含 WebKit 的 PSS 峰值约 284 MiB。完整并发视图、端到端时延和八小时增长也缺少同版本合格证据。
- **厂商 1，原生环境。** 固定的原版 ACP 与交互终端仍有工具、插件和技能差异。四路都没有提供可比对的记忆位置。核对范围见[适配器选型](decisions/0020-vendor-parity.md)和 `independent/upgrade19/four-way.json`。
- **工程 1，远端 CI。** 两平台本地检查有记录。HTTPS 和 SSH 均无法向仓库验证写权限，未取得这个提交的 macOS 和 Linux GitHub Actions 成功记录。`checks/ext19.json` 与 `checks/delta/ssh19.json` 是只读预检结果。

## 离线复核

解压整包后在 `target/delivery19/` 目录先运行 `shasum -a 256 -c SHA256SUMS`。以下命令只用 Python 3 标准库，无需启动应用或登录。它会核对原版报告、两个安装包的摘要、操作与回执、截图和帧时，并输出实测结论。

```bash
python3 evidence/round10/checks/verify-evidence.py
python3 evidence/round10/checks/verify-evidence.py --case R-6
python3 evidence/round10/checks/verify-evidence.py --step blank19 1005
```

默认退出码 0 只说明文件之间可核对。加 `--require-pass` 后本轮应返回 1，表示验收未通过。校验错误返回 2。该工具不代替重新执行测试。`checks/controls.json` 列出控件字段顺序，不保留输入框的内部值。原始 .result 仅在临时验收目录，交付材料包含脱敏文字、控件和摘要。原报告的交付映射说明了 19 页主目录路径替换。

## 查证方式

从 `target/delivery19/evidence/round10/` 开始。默认数字指 `upgrade19/` 的界面步骤，`blank` 指 `blank19/`。每个窗口的 `steps.tsv` 记录操作和原回执摘要，`rendered.jsonl` 可查文字，`controls.jsonl` 另列控件，`steps/` 含选定截图。`mac/`、`linux/` 为平台记录，`checks/` 放复核脚本及索引。下表自动化入口按 `checks/index.json` 逐项核对，含 36 条 Rust 测试映射、6 条前端测试映射、3 条安装包操作和 3 条独立核验。测试名可覆盖多条需求。

独立验收 Agent 未参与产品实现，自行设计和操作两个窗口。`independent/upgrade19/round10.md` 记录结论。`current-version.tsv` 标注 86 行证据来源及是否亲测。`tests-by-id.tsv` 和 `observations-10.tsv` 包含编号、设计条件、测试与核对键。最终条件和产品意图见 `scope-results-10.tsv`，保留项见 `retained.tsv`。同级的 .json、.log 及 .tsv 短名默认指该独立验收目录，`audit19/` 从 `independent/` 起算。脚本在 `independent/scripts/final19/`，原始与存档散列在 `source.json`。

独立验收共记录 177 条去重观察，171 条匹配。未匹配项为 `T8_preserved`、`V3_terminal_only_iwork`、`idle_client_memory`、`tree_frames19a`、`tree_frames19b`、`R6_plan_tui`。逐条边界见[第十轮复测](evidence/round10.md)。观察条数不能换算成需求通过率。

## 十六项最终验收

| 条款 | 用例或核验条件 | 独立判定 | 步骤或记录 | 所见与边界 |
| --- | --- | --- | --- | --- |
| 功能 1 | 无项目时提示，添加测试仓库后单发请求自动创建并启动。 | 通过 | 298–308、423–433、476–479、Parcel19.jsonl | 已有多个项目，未预选项目或开对话，发送文字和两个附件，回执明确 Parcel19 新任务，进入队列并发来含附件标记的十议题信。 |
| 功能 2 | 十任务同时存在，五类信全部操作只经 UI，核对任务续跑。 | 通过 | 309–422、476–491、598–744、825–889、1079–1092、inbox_received.jsonl、checks-letters.json | 单独创建 12 个并存任务再加十项父任务。五类信和全部回复方式均有真实运行，含纯文本、部分/全拆、代码和非代码退回。验收结果以及 face.py 单文件合入单独核对。 |
| 功能 3 | 同一封十个议题，单击拆分，一对一回收所有成果及执行记录。 | 通过 | 477–510、954–979、Parcel19.jsonl、ten-console.log | 实际十项成果完整回收，一次操作拆分，目标代码只有在用户通过后才合入。独立算例 1825 项及原有任务单测 57 项均通过。 |
| 功能 4 | 同根各有至少一个 Claude 和 Codex 子任务各自交付。CLI 未登录记受阻。 | 受阻 | 3–6、blank 181–184、preflight.json | Claude Code 2.1.358 未登录。不能在同一根任务下取得两个真实厂商各自交付的证据。 |
| 功能 5 | 全程无权限请求。单独验证厂商剩余权限请求自动处理。 | 通过 | protocol.tsv、blank/protocol.tsv、blank 431–434、842–852、audit19/proof/ac953c468ec0/surface-reviewed.json | 两套真实 Codex 窗口均未向用户提出权限询问。包括原厂计划实施与等待命令，内容问卷仍以信件呈现。不能据此推定未登录的 Claude 也已通过。 |
| 数据 1 | 同文件同一行冲突、原状态保留、失败退回、后续双值合并。 | 通过 | 1093–1107、1156–1195、arrivals/、watch-weave.jsonl、Weave19.jsonl | 同一行的不同颜色同时存在，合并冲突有回退记录，最终为 coral+navy，保留用户本地新提交。额外工作区瞬时观察见 T-8。 |
| 数据 2 | 每个状态强制重启，检查任务、信件、答复和副作用不丢、不重放。 | 通过 | 236–273、1728–1737、1812–1896、1970–1979、supplement-interruptions.json、checks-dual.json | 三次中断前分别捕获不同状态，合计覆盖全部九个内部状态。就绪 647、757、669 ms。检查被中断，旧进程退出，原设计命令一次。模型仅报文字，系统提醒再发信，UI 明确重新交付后重新检查通过。两端争用答复、待答和已答重启见同版旁证。 |
| 数据 3 | 含旧审批和助手的库副本两次迁移，对照备份与历史，未完成会话由 UI 唤醒新工作区。 | 通过 | initial.txt、890–953、before-final.txt、settled.txt、supplement-install.json、upgrade/upgrade19-rollback | 旧版副本和备份均为 15 条原事件，2 个项目任务、1 份只读归档、1 次迁移，四类旧待处理失效。66 个新增后相同旧摘要，旧程序回退核验一致。另核同包 Ubuntu 两次打开，以及 resume19 续接、退回、换模和重启。 |
| 数据 4 | 长测连续 8 小时且十个真实开发任务，非人工修库，逐次检查后台及 UI 连接、关键 ID 和代码。 | 未通过 | host-summary-final.json、Parcel19.jsonl、ten-console.log、performance19.json、settled.txt | 同提交既有十项真实子开发，也有两组共 22 项独立开发实测。升级宿主采样 03:30:12–04:08:11 UTC，480 次客户端和后台均识别，含三次定向强杀，无法折算成 8 小时。旧提交长测不代替本轮。 |
| 数据 5 | 旧基线 14 与 500 节点缩放 P95，分别核对 4、16 并发，记录长时内存与逐项阈值。 | 未通过 | performance19.json、idle19.json、native-metrics19.json、checks-performance.json、checks-idle.json、host-summary-final.json、第14章 | 两次 500 节点缩放 P95 为 61 和 42 ms，均高于 16.7 ms。空闲客户端含 WebKit 的 PSS 峰值 291147 KiB。两套各 200 次按键 P95 为 50.139 和 52.168 ms。已核 4 和 16 并发、排队和交付，缺完整重视图及同提交 8 小时曲线。 |
| 厂商 1 | 原厂同目录工具、MCP、技能、插件、记忆位置相同，增量只有 iwork。 | 未通过 | 1078、four-way.json、iwork-inventory.json、direct-acp.json、terminal-first.json、tui-manifest.json | 四路均识别测试库 TIDAL-851，原厂 ACP 与 iWork 保持 59 个技能及 12 个插件，但 TUI 和 exec 另有 visualize，交互终端还多出 codex_tui，工具清单差异未限于五个 iWork 工具。未获得记忆位置，Claude 未登录。 |
| 厂商 2 | 原生子代理与后台命令完成前不算停止。以 begin/end 和任务状态时间交叉验证。 | 通过 | 1482–1527、1550–1555、1621、1634–1654、checks-final-state.json、lifecycle.jsonl、watch-*.jsonl | 以可用的 Codex 实测。原生子代理执行 62 秒且对应 iWork 节点 0 个子任务，提交后仍执行中，进程结束后才待验收。后台命令运行超过 100 秒，早交付与两次更正均未提前开启下一回合。此项不推断 Claude 也已实测。 |
| 厂商 3 | 全程无 iWork 对用户与仓库厂商配置写入。仅记录不含凭据的元数据。 | 通过 | audit19/monitor/accept19-whole/{scope.json,verdict.json,verdict-paths.tsv}、audit19/monitor/control-179877301229/verification.json、config-checks.json、audit19/proof/ac953c468ec0/vendor-io.json | 两主窗启用前至停止后监测 3505.529 秒。96 个目录共 1060 个指定非凭据路径。用户配置和原项目元数据无变化，工作区只观察到测试库两份原有文件的首次检出。没有凭据读取或内容散列。原本不存在的路径不能排除采样间隙的瞬时建删。 |
| 工程 1 | 同一提交下全部检查、本地和 macOS/Linux CI 及许可证记录。 | 受阻 | tests-by-id.tsv、gates19.json、fmt19.json、checks/ext19.json、mac/{checks19,lint19,reopen19,mac-19-*,smoke19mac-ci}、linux/ | 独立副本 cargo fmt --all --check 通过。同版本机双平台构建、回归、类型和静态检查有记录。三个常规忽略项均单独通过。缺远端 CI 的成功证据，推送预检不能获取用户名，SSH 预检主机验证失败。 |
| 工程 2 | 已删除模块和逻辑应仅存在旧解码兼容。审计发布包目录与界面、给定的静态检查日志。 | 通过 | audit19/proof/ac953c468ec0/{audit-scope.md,production-audit.tsv,proto-routes.tsv,route-checks.tsv,vendor-io.json,package-ledger.tsv,package-evidence.json,surface-reviewed.json,engineering-evidence.json} | 核对 243 个生产、构建及协议相关对象，148 个协议分支、32 组路径断言及两平台每包 10110 个文件。复核 3168 页实际记录。旧名限兼容数据、停用路由、原厂输出及风险说明。无旧权限模式、沙箱、助手、自有记忆或自动审查的有效入口或运行路径。 |
| 工程 3 | 全新安装与升级各一套隔离宿主，验证安装产物、登录私密边界和可用性。 | 通过 | origins/provenance.json、1–16、blank 1–37、initial.txt、checks-linux.json、checks-install.json | Mac 两份托管窗口的客户端和后台均与 ZIP 解包一致，分别空白安装和旧版升级。Ubuntu 正式 deb 的两条安装路径均两次重开，且程序与清单摘要匹配。Linux 登录自启启用、停用和清理另核。 |

## 四十八条编号需求

### 总入口

| 编号 | 独立用例 | 判定 | 自动化测试或核对入口 | 步骤或记录 | 结果和边界 |
| --- | --- | --- | --- | --- | --- |
| O-1 | 想法入口空项目与唯一区域 | 通过 | `o1_o5_reception_does_not_block_or_invent_a_project` | 1–9、blank 1–13、298–308、423–433 | 无需开对话或先选项目，从唯一入口发出文字、文本和图片。无可用项目时引导添加。 |
| O-2 | 明确归属及改归属 | 通过 | `o2_o3_o6_o7_receipt_restores_original_limits_index_and_relinks` | 1299–1301、1337–1422、lag.jsonl、checks-links.json | 分别核实新建、追加及子任务回执、原因、位置，相同原话和目标重建，旧任务已取消，新旧两边可互跳。在 Paper19 留下 lag.note，Bridge19 没有该改动。 |
| O-3 | 逐字原话和背景 | 通过 | `o2_o3_o6_o7_receipt_restores_original_limits_index_and_relinks` | 298–308、423–426、checks-letters.json | 核对多段用户原话逐字包含，父任务内部代号另作补充背景，原话与背景的位置分别显示。 |
| O-4 | 多项目候选 | 通过 | `o4_choices_are_deferred_and_single_use` | 1299–1336、checks-links.json | 原话明确两个项目同等合适。Paper19 和 Bridge19 两张候选出现，先查树未建任务，选择后只有一条属于 Paper19 的新任务。 |
| O-5 | 总入口并行接收 | 通过 | `o1_o5_reception_does_not_block_or_invent_a_project` | 298–308、424、1108–1155、1258、checks-entry.json | 总入口创建写代码任务并保留下一条查询。连续七条询问和调度各保留一次。1138 后提交期间短暂禁用，1140 过早填入失败，1141 可输入，核对未发内容后仅补发缺项。 |
| O-6 | 其他项目仅索引 | 通过 | `o6_o7_waiting_query_counts_open_questions_with_no_letter_details_or_notifications` | 801–810、1053–1062、1286–1298、origins/r1-source.json、checks-entry.json | 只读索引含 id、project、parent、title、status、goal，目标前 200 字精确匹配，第 201 字与信件、完整目标和会话里的三段标记均未出现。跨项目派生另见 T-11。 |
| O-7 | 入口查询取消重试 | 通过 | `o7_reverse_order_exclusions_and_project_qualified_targets` | 1108–1163、1258–1261、1749–1758、1780–1841、checks-entry.json、checks-final-state.json | 否定、跨项目重名、反序、题名含“的”和“任务”等多项请求连续发出，4 个明确对象取消，3 个保护项保持等待。路径移走后原任务出错，仅询问未重试。路径恢复并明确要求后在同一任务完成，reopened.txt 内容 FERRY-477。 |
| O-8 | 跨应用快捷键 | 通过 | [`linux_native.py`](../client/tests/packaged/linux_native.py) | 同版 Ubuntu 旁证 linux/file19/native.jsonl、linux/file19paste/native.jsonl，独立 checks-linux.json | 两次均先在 iWork-Shortcut-Control 前台，触发后 iWork 前台总入口接收 O8-CROSS-APP-629。对照实际 deb 中安装文件摘要。未在本台 macOS 抢占其他窗口焦点。 |

### 收件箱

| 编号 | 独立用例 | 判定 | 自动化测试或核对入口 | 步骤或记录 | 结果和边界 |
| --- | --- | --- | --- | --- | --- |
| I-1 | 双栏正文与回复 | 通过 | [`desktop.test.tsx`](../client/src/ade/desktop.test.tsx#L43) | 598–655、659–696、697–721 | 双栏切换期间可看完整正文，操作使用原收件箱。选择、确认、议题、通知和验收无需跳到详情。 |
| I-2 | 五类信全部操作 | 通过 | `i2_i6_i7_multiple_answers_are_batched_and_notices_never_block` | 476–491、598–744、825–889、1079–1092、967–974、inbox_received.jsonl | 选择、确认含否定、议题部分开和一次全开、三者纯文字，通知只读，验收退回及再次通过合入或保留分支均走收件箱。十份回执逐项验标记，另两项按分支结果核查。 |
| I-3 | 中断续接 | 通过 | `i3_i5_r6_unanswered_original_form_survives_recovery_and_wakes_once` | 236–273、511–549、crash-native_wait.json、watch-guardrail-leafrefusal-covercard-masttail.jsonl | 强杀后收件箱内继续两项，放弃占位任务。执行记录可查，放弃项为已取消，旧 PID 退出且未落下 end。 |
| I-4 | 缺字段不送达 | 通过 | `r1_i4_reject_invalid_batch_and_letter_without_side_effects` | 602、654、checks-letters.json、1209–1233 | 发信故意漏填 impact，工具返回 INVALID_ARGUMENT 并点明字段。故意漏项测试未进入待答列表，之后补全的归档目录问题可见。另核派生漏填 reason 整批被拒。 |
| I-5 | 原任务续跑与去重 | 通过 | `i5_failed_write_is_atomic_and_duplicate_returns_same_receipt_after_reboot` | 152–273、511–549、1991–2056、checks-native.json、supplement-dual.json、checks-server.json | 同一根任务先后同意与不同意，两条附记送达，两个已答页不可重发，命令只运行一次。另核对同版双客户端左右窗抢答和同时合入，失败端均显示已处理，只有一份回执进入任务。另一个双信试验两项以系统消息排队，强杀后相同标识顺序进到同一回合。 |
| I-6 | 进度留在执行记录 | 通过 | `i2_i6_i7_multiple_answers_are_batched_and_notices_never_block` | 598–611、959–964、1209–1233、checks-delivery.json | 执行和子任务结果进入执行记录。待答复列表只见正式来信与原有续接，没有过程工具消息。 |
| I-7 | 旧信优先与筛选 | 通过 | `i2_i6_i7_multiple_answers_are_batched_and_notices_never_block` | 598–611、637–655、656–669、checks-letters.json | 先显示待答复，通知单列且可标为已读，类型筛选后按对应字段作答。通知不进入待答复数。 |
| I-8 | 信件和节点互跳 | 通过 | `checks-letters.json / I8_A2_both` | 697–721、checks-letters.json、attachment-proof.json | 先从待答信一键查看任务树，再从任务详情「信件 1」回到对应信件并答复。 |
| I-9 | 交付证据预览 | 通过 | [`evidence.test.tsx`](../client/src/ade/evidence.test.tsx#L22) | 680–696、972、1181–1186、checks-letters.json | 验收内可以核对改动、检查、方法和遗留，proof.png 可在当前页查看并缩放。 |
| I-10 | 连续键盘操作 | 通过 | [`desktop.test.tsx`](../client/src/ade/desktop.test.tsx#L43) | 613–636、640–652、checks-letters.json | 保留无焦点起点，键盘切换、数字选择、进入回复及发出，第二封用纯文字确认目标。 |

### 任务树

| 编号 | 独立用例 | 判定 | 自动化测试或核对入口 | 步骤或记录 | 结果和边界 |
| --- | --- | --- | --- | --- | --- |
| T-1 | 树的缩放折叠搜索 | 通过 | [`canvas.test.tsx`](../client/src/ade/canvas.test.tsx#L5) | 480–510、1196–1208、1234–1256 | 左右方向、折叠、缩放、搜索 heaviest 和恢复。十子树、五层树分别取图和控件记录。 |
| T-2 | 节点实时栏位 | 通过 | [`desktop.test.tsx`](../client/src/ade/desktop.test.tsx#L91) | 483、509、821–824、934、954–961、975–979、1205 | 父节点从 0/10 经 8/10 到 10/10，待答复数随交付转为 1 并在验收后清零，节点可见标题、用量、状态、厂商及进度。 |
| T-3 | 人工与工具派生深度 | 通过 | `t3_t4_depth_five_and_minimal_inheritance` | 477–510、1234–1254、1397–1422、blank 504–597、checks-links.json、checks-prereq.json | 答复议题、Agent 自主派生、手动派生三条路径。缺 reason 被拒，补齐后能看到 NORTH-554 和派生原因。五层止步，第六层返回 INVALID_ARGUMENT。另有同根前置依赖和因取消分别决定是否继续。 |
| T-4 | 上下文精简继承 | 通过 | `t3_t4_depth_five_and_minimal_inheritance` | 504–506、1397–1422、2057–2130、closed-children.json | 按同一时刻展示十个节点补查时，默认缩放只渲染八个，缩至 50% 后十个都可操作。逐个核对首轮消息均含独立目标、背景和原话栏，无 PARENT-0149 或父任务两份附件的专有标记。已完成详情没有插话按钮，保留基于它新建。 |
| T-5 | 工作区独立 | 通过 | `t5_t7_t8_parallel_edits_survive_conflict_and_can_be_resubmitted` | arrivals/、watch-weave.jsonl、Parcel19.jsonl、Weave19.jsonl、checks-palette.json | 同一行两个不同子任务改动，时间记录重叠约 4.26 秒，工作目录不同。目标工作树初始保持 paper，两份子任务分别为 coral 和 navy。 |
| T-6 | 十项议题拆分 | 通过 | `t6_t7_i5_ten_topics_return_in_one_message_and_reply_only_once` | 477–510、961、checks-letters.json | 一封议题信包含十个勾选项和两个附件的标记，点击一次全部开成子任务，父节点直接变为 0/10。 |
| T-7 | 子任务交回 | 通过 | `t7_no_unchecked_child_edits_are_lost_or_sent_to_parent` | 934、954–979、Parcel19.jsonl、ten-console.log、blank 644–675、checks-prereq.json | 十份代码子任务结论和改动、遗留逐个核对，系统执行检查再合入父分支。合入目标前独立 1825 项和自带 57 个单测都通过。另核前置取消后获准继续的非代码子任务 13×47=611 已回收。 |
| T-8 | 相同行冲突恢复 | 通过 | `t5_t7_t8_parallel_edits_survive_conflict_and_can_be_resubmitted` | 1093–1107、1156–1181、watch-weave.jsonl、weave-transient.json、checks-palette.json | palette.txt 发生冲突，子任务收到文件名并解决。03:44:02.010 父工作区有 Git 临时冲突标记，03:44:03.179 已恢复 coral。分支 d4cfa70 全程不动至成功合并 bc67924。额外的每次采样均无临时标记断言不满足，单列保留。 |
| T-9 | 目标分支合入 | 通过 | `t9_captured_root_ignores_dirty_files_and_rejects_concurrent_target_changes` | 825–841、967–979、1181–1195、Weave19.jsonl、Parcel19.jsonl、blank 684–748、blank/BlankReed19.jsonl | 脏工作区拒绝合入，重发验收。新提交后重做检查再合入。十任务清理在界面完成稍后收敛。另核通过未合入，确认框取消仍为原提交 184ca595，重新确认时合入 533e849b 并生成双亲 6a6ed608。两次均无远端。 |
| T-10 | 整树取消并保留改动 | 通过 | `t10_t11_prerequisite_failure_and_cancellation_keep_finished_children` | 1759–1779、1951–1979、blank 594–643、Paper19.jsonl、checks-final-state.json、checks-prereq.json | 提示 2 个未结束子任务、共 3 个，取消后两个待答复都撤回，三个工作区和分支原样保留。另实测执行中取消，强杀前已进入 cancelling，重启后为已取消，工作区仍有 bell.txt 和 knoll.txt。 |
| T-11 | 跨项目单独验收 | 通过 | `checks-links.json / T11_separate` | 1397–1422、1533–1540、1578–1595、Blink19.jsonl、Bridge19.jsonl、checks-links.json | Blink19 子任务单独出现验收信，按钮合入该仓库并收敛为一个树和分支，父仓库前后摘要相同，没有 link.py。父任务收到两项结果，BAY-774 验证通过。 |
| T-12 | 用量合计 | 通过 | [`desktop.test.tsx`](../client/src/ade/desktop.test.tsx#L91) | 959–961、1196–1208、checks-delivery.json | 同屏 11 节点显示自身和含子树用量，叶节点自身等于合计。按界面精度换算子项和约 154.8 万，父显示 1.5M，符合四舍五入。 |
| T-13 | 任务详情和插话 | 通过 | `ade::signals::tests::t13_a4_interjections_follow_visible_output_even_after_reopen` | 504、697–721、1344–1359、1508–1527、1634–1654、blank 320–365 和 445–485 | 可看目标、状态、信、改动、交付和执行记录。首次交付后的后台命令还在运行，此时连续发送 K-251 和 K-876。第 1 份保留，新交付显示两个代号和最终样式。规划插话跨页仍在。 |

### 执行环境

| 编号 | 独立用例 | 判定 | 自动化测试或核对入口 | 步骤或记录 | 结果和边界 |
| --- | --- | --- | --- | --- | --- |
| R-1 | 工具权限和原子批量 | 通过 | `r1_r2_bound_catalog_and_no_forged_caller` | 1053–1072、1209–1233、1262–1269、audit19/proof/ac953c468ec0/route-checks.tsv | 对另一任务和信件的访问受拒。缺派生原因的批次没有部分落地，自撤信后才能提交。另逐项检查 5 个任务工具与总入口 7 个工具的分流。 |
| R-2 | 追加提示词边界 | 通过 | `ade::contract::tests::r2_r5_r7_contract_trace_is_structural` | blank 187–204、216–253、blank/protocol.tsv、protocol.tsv、checks-blank.json | 默认 236 字，500 字标记实到且边界拦住 501，支持恢复。任务与总入口均走标准 append，只有默认工具说明或简短分派说明。未将登录信息或任务目标放到系统提示词内。Claude 无法实跑。 |
| R-3 | 默认与边界并发 | 通过 | `r3_next_turn_rejoins_at_the_tail_of_the_ready_queue` | 3–6、blank 187–204 和 859–1120、152–237、1660–1743、performance19.json、supplement-one.json、checks-priority.json | 默认 4，可设 1 和 16 且拒超限。单名额共 9 段互不重叠，旧答复先于两个早入队的新任务，后两者先来先执行。上限 4 与 16 时，分别有 32/124 与 37/152 个样本占满且排队。两组 5 与 17 份验收及合入可核。 |
| R-4 | 待答复释放执行名额 | 通过 | `r3_r4_woken_task_precedes_new_and_forms_return_slots` | 152–237、238–273、511–549、blank 864–1119、lifecycle.jsonl、checks-queue.json、supplement-one.json | 上限 1 时两个独立原厂表单等待，第三任务 guardrail 已启动，第四项排队。两答复排队，强杀后经续接分别处理。另核单名额下重新唤醒的答复排在新任务前。1005 两项执行中只有一项实际占位，另一项尚未获检查名额。 |
| R-5 | 完全权限 | 受阻 | `ade::mcp::r5_select_once_without_changing_future_permissions` | 3–6、blank 181–184、431、842、protocol.tsv、blank/protocol.tsv、audit19/proof/ac953c468ec0/vendor-io.json | Codex 新建和续接均先设完全权限并确认，两个计划实施回合均不要求用户审批。未见档位或开关。Claude Code 2.1.358 无登录，无法完成其完全权限实测。 |
| R-6 | 厂商能力保留 | 未通过 | `ade::updates::lifecycle_tests::r6_idle_before_background_terminal_exit_is_not_turn_completion` | checks-final-state.json、checks-native.json、checks-timers.json、blank 320–484 和 790–855、four-way.json | Codex 原生子代理、后台命令、一次性等待、/plan、原厂同步和异步问卷均有实测。同步跳过回执 answers 为空，字体待定。与原厂终端的工具清单仍有差异，未证明全部保留。未创建持久定时，Claude 未登录。 |
| R-7 | 默认模型和报告 | 通过 | `ade::tests::r5_r7_only_set_the_mode_by_default_and_pass_explicit_choices` | 722–744、886–888、923–930、blank 23–37 和 69–74、sessions.json、blank/sessions.json | Codex 默认报告 gpt-6.2-sol，未指定不发模型或思考强度。升级窗仅一回合指定 gpt-6.1-sol 和 low，首装窗两次项目默认指定均可见 Model 和 Effort。Claude 无法实跑。 |

### 厂商接入

| 编号 | 独立用例 | 判定 | 自动化测试或核对入口 | 步骤或记录 | 结果和边界 |
| --- | --- | --- | --- | --- | --- |
| V-1 | 版本、身份与禁选 | 通过 | `ade::provider::v1_versions_are_numeric_and_follow_the_wire_minimum` | 1–9、blank 181–184、preflight.json | 两端均报告 Claude Code 2.1.358 未登录，不可选且提示登录。Codex 0.180.0 可用，手动重新检测后得到模型和额度。 |
| V-2 | 双厂商 ACP 实跑 | 受阻 | `ade::updates::lifecycle_tests::v2_r6_preserves_message_identity_but_not_prior_session_replay` | preflight.json、protocol.tsv、blank/protocol.tsv、1493–1497、1951–1979、supplement-stream.json、audit19/proof/ac953c468ec0/package-evidence.json | 包内 0.120.1 与 2.18.0 原版适配器。Codex 新建、续接、流、取消和用量可查。同版任务切页恢复后逐段核对 55 行内容顺序及数字。Claude Code 未登录，无法判定整项通过。 |
| V-3 | 终端环境对照 | 未通过 | `four-way.json` | 1078、four-way.json、direct-acp.json、terminal-flags.json、tui-manifest-meta.json | 同目录下 iWork 的 134 项工具比原厂 ACP 的 129 项只多五个协作工具。但交互终端另有 12 项 codex_tui 工具，交互和 exec 另有 visualize 插件与技能，四路都不能给出记忆位置。CLI memories 关闭、external_agent_memory_import 开启，不能据此推断位置一致。Claude 未登录。 |
| V-4 | 绑定厂商改模型 | 通过 | `v4_migrated_task_can_choose_a_vendor_only_until_the_first_new_turn` | 722–744、886–888、923–930、protocol.tsv | 已运行的任务不能换厂商。选择 gpt-6.1-sol 与 low 并在原信答复后下一回合生效，TACK-493 和实际参数可查。 |

### 项目与通用能力

| 编号 | 独立用例 | 判定 | 自动化测试或核对入口 | 步骤或记录 | 结果和边界 |
| --- | --- | --- | --- | --- | --- |
| A-1 | 完整项目操作 | 通过 | `clone_reports_strictly_increasing_progress_ending_at_100` | blank 3–37、75–89、148–184、blank/BlankLeafMoved19.jsonl、blank/Pier19.jsonl | 添加、初始化、创建、置顶、移动后重定位、移除并恢复原任务均经界面。别名、已有独立工作区和嵌套子目录未重复计入。本机克隆与源 HEAD 和文件完全相同。 |
| A-2 | 三处附件传递 | 通过 | `a2_file_limit_is_inclusive_and_corruption_is_reported` | 298–306、476–479、697–721、881、blank 208–212、attachment-proof.json、checks-linux.json | 总入口、插话、答复各附图片和普通文件，核对四份回复和插话附件字节及模型回读的标记。恰好 20 MiB 接受，多一字节拒绝。 |
| A-3 | 配额模型降级 | 通过 | `ade::updates::tests::a3_only_meter_percentages_survive` | 3–6、blank 181–184、preflight.json | Claude 不可用时模型和额度均显示横线。Codex 实际显示 9 个模型，重新检测时显示短周期剩余 94%，项目选择的 gpt-6.1-sol 与全局跟随厂商的 gpt-6.2-sol 可分辨。 |
| A-4 | 历史检索导出删除 | 通过 | `a4_history_cursor_is_exclusive_ordered_and_scoped_to_one_task` | blank 94–114、130–147、749–760、890–953、checks-linux.json、checks-support.json | 历史搜索可按题名、记录中独有的 IVY--983 和旧私聊内容找到。删除试验只操作本次合成记录。另核对同版正式 Ubuntu 导出的 210 字节和内容摘要，以及 alive19 中删除前后仓库、未合入文件和厂商会话文件的元数据。 |
| A-5 | 手动创建 | 通过 | [`load.py`](../client/tests/packaged/load.py) | blank 39–74、103–129、23–52、checks-core.json | 手动选项目与厂商、代码与非代码两类任务。标题空与 61 字、空目标被拒，1 字与 60 字任务分别执行并交付。 |
| A-6 | 提醒与应用角标 | 通过 | `notice19/notice-check.jsonl` | 同版 Ubuntu 旁证 linux/notice19/notice-check.jsonl、checks-linux.json | 独立交叉核实程序与 deb 一致。dunst 和 D-Bus 实际收到新的待答复通知，标题角标 4、3、2、1、0 依次减少，归零后标题清除数字。 |

## 八条产品意图

| 条款 | 用例或核验条件 | 独立判定 | 步骤或记录 | 所见与边界 |
| --- | --- | --- | --- | --- |
| 意图 1 | 从唯一入口发想法，在收件箱处理决定，在树追踪演进。不能依赖隐藏会话。 | 通过 | 1–16、298–308、422–433、476–510、blank 1–13 | 首屏是唯一入口。无项目时提示添加，在已有项目时直接分派、收件箱决策和打开任务树均可达。 |
| 意图 2 | 核对包内进程、协议和架构测试，复用现有可用设施。新增状态和工作区不冲突。 | 通过 | 第7章、第12章、checks-server.json、supplement-stream.json、audit19/proof/ac953c468ec0 | 原有本机对端校验、发布清单、ACP、订阅和制品继续使用。新任务、信件、工作区、投递和旧数据隔开，两个客户端安装包均可打开。渲染性能另列第14章。 |
| 意图 3 | 所有可见设置及会话不带手动或自动权限档位，无沙箱审批，完整保留厂商权限。 | 受阻 | R-5、protocol.tsv、blank/protocol.tsv、audit19/proof/ac953c468ec0/route-checks.tsv | 无权限档位、用户审批和沙箱入口。Codex 实测新建和续接先确认完全权限。Claude 2.1.358 无登录，不能验证实际权限。 |
| 意图 4 | 同目录原厂工具、记忆位置、配置、技能、插件对照和后台流程实证。不得新增 iWork 自有记忆。 | 未通过 | four-way.json、terminal-flags.json、audit19/proof/ac953c468ec0 | 未查出改写原版 ACP 的行为。命令行和交互终端的能力清单有差异，原样一致的标准没有满足，记忆位置未核实。 |
| 意图 5 | 仅两个 ACP 适配器，原厂 CLI 版本、登录和挂载工具符合。确认没有其他厂商。 | 受阻 | preflight.json、protocol.tsv、blank/protocol.tsv、audit19/proof/ac953c468ec0/package-evidence.json | 只见两家对应适配器、厂商 CLI 版本与附加说明。Codex 实际运行，Claude 未登录，不能取得实机记录。 |
| 意图 6 | 人工和派生任务直接选择厂商，执行至验收无自动审查或角色环节。核对旧代码删除。 | 通过 | 3–6、blank 23–74、477–510、934–979、audit19/proof/ac953c468ec0 | 直接选择厂商和模型。子任务按分支检查后直接回收，不存在虚拟助手、角色管理和自动代码审查。 |
| 意图 7 | 所有 48 条及终验均需同一最终提交，不能分批放宽。 | 未通过 | observations-10.tsv、scope-results-10.tsv、current-version.tsv | 整轮只采同一提交及其两平台构建。终端环境差异、性能和时长仍未满足。未以其他版本的实测填补。 |
| 意图 8 | 不同 Agent 设计步骤、留证并报告。有未通过项不可并入 main。 | 部分 | origins/、attempts.tsv、current-version.tsv、tests-by-id.tsv | 独立设计并验收，只记录结果，未改产品或数据库。分支 ade-task-first 仍未通过所有门槛，不具备自动合并条件。未逐一回放每个历史提交。 |

## 旧基线保留项与范围

| 条款 | 保留部分 | 判定 | 证据和边界 |
| --- | --- | --- | --- |
| FR12 | 流式输出、取消和关窗继续 | 通过 | 1482–1497、1621 和 1759–1779，另核同版 alive19 的生命周期。窗口关闭、客户端 9775 退出后后台 8682 接续，期间有待验收信，重连客户端 17432 完成合入。 |
| FR15 | 用量和账户状态 | 通过 | 首启、实际模型、额度或横线见 3–6、blank 181–184。1205 同屏 11 节点用量和父合计，928 有输入、输出和缓存细分。 |
| FR18 | 本地历史和保留 | 通过 | blank 94–147、749–760、890–953，另核同版 alive19/history*.json、linux/file19/native.jsonl。历史删除前后仓库、未合入分支和厂商会话文件元数据相同。 |
| FR19 | 项目管理 | 通过 | blank 3–37、75–89、148–184。重定位、移除再加时仓库记录和独立工作区保留。本机克隆不访问外部仓库。 |
| AC10 | 退出重连、故障恢复 | 通过 | 三次重启的九类状态见 supplement-interruptions.json，同一后台在关窗、退出、重连时未换 PID 见 supplement.json closed。核对双答去重及三项重复提交和重复合入防护。 |
| AC19 | 4 路和 16 路 | 部分 | performance19.json 重算 124 和 152 次进程采样、22 份验证与合并历史。另有同版 500 节点帧时超限，未证明 4 路重视图流畅。 |
| AC33 | 图片和普通附件 | 通过 | 298–306、476–479、697–721、881、blank 208–212。Ubuntu 另以安装包相同二进制核对拖入、选择、粘贴与大小限制。 |
| AC34 | 本地及克隆、恢复 | 通过 | blank 3–37、75–89、148–184 及 checks-blank.json，独立工作区及剩余分支的摘要和工作树记录不变。 |
| 第7章 | 本地进程和分层 | 通过 | 同提交 Cargo.toml、iwork-ipc/src/peer/mod.rs、iwork-client-core/src/ade.rs:10、iwork-agent-acp/Cargo.toml，依赖检查和两份包清单均可核。Rust 后台、官方 ACP SDK、Tauri、Protobuf、本机身份校验、订阅及 16ms 合并，重连见 supplement-interruptions.json。渲染性能单列第14章。 |
| 第8.3节 | 认证与合规 | 通过 | preflight.json、3–6、blank 181–184、audit19/proof/ac953c468ec0/{vendor-io.json,package-evidence.json}、audit19/monitor/accept19-whole/verdict.json。沿用厂商原版程序与登录流程，未见代接登录、读存转发凭据、代付或转售。仅核产品行为，未判断厂商合同。 |
| 第12章 | 持久化、投递和恢复 | 通过 | 同提交 iwork-store/src/ade/mod.rs:170–183,214–260 的事件、投影、待发和命令去重同事务。iwork-core/src/ade/schedule.rs:159,219 以及 recovery.rs:38 对未确认另记，不静默重放。三次重启、异步问卷、用户续接与双端争用的结果见 supplement-interruptions.json、supplement-dual.json。 |
| 第14章 | 性能 | 未通过 | performance19.json、idle19.json、native-metrics19.json。无活跃回合，500 节点各 300 帧 P95 为 61/42 ms，静止树 P95 均 24 ms。含 WebKit 两个子进程的空闲 PSS 峰值 291147 KiB。两组各 200 次原生按键 P95 为 50.139/52.168 ms，九次重开后的外部文字可读中位 1887 ms。后台和客户端空闲 CPU 均达标。缺同版长时运行、4/16 重视图的全项结果。 |

| 条款 | 用例或核验条件 | 独立判定 | 步骤或记录 | 所见与边界 |
| --- | --- | --- | --- | --- |
| 旧基线 | FR12、FR15、FR18、FR19、AC10、AC19、AC33、AC34 与第 7、8.3、12、14 章逐项核对。 | 部分 | retained.tsv、第14章、performance19.json | 十二项分开列示。AC19 的 4 与 16 路实测不足以证明重视图流畅，第14章帧时超限且缺少同版 8 小时证据。 |
| 非目标 | 不得出现额外厂商、角色/流程、自有记忆技能、MCP 管理、预览、权限档位、远程或预算能力等。 | 通过 | audit19/proof/ac953c468ec0/{production-audit.tsv,route-checks.tsv,package-evidence.json,surface-reviewed.json}、preflight.json | 逐项核对两厂商、工具表、受理路由、生产入口、设置、构建和桌面控件。未发现额外厂商、角色编辑、任务互问、MCP 管理、自建记忆、远程、多用户、预算、PR、Issue 或 Windows 发布能力。厂商自身插件和兼容解码不计为 iWork 功能。 |

## 早期记录

第九轮产品提交为 `4b4172481ae093edc6162e0dccc770ca5c185864`，见[第九轮历史复测](evidence/retest.md)。`git show f35668432bb3c3d43de871ece288305582a1014d:docs/acceptance.md` 可恢复第八和第九轮的独立表格。早期工程、桌面和性能记录见[工程检查](evidence/engineering.md)、[桌面记录](evidence/desktop.md)和[长期运行](evidence/performance.md)。早期文档中的 `target/delivery/evidence/` 在本次整包里对应 `target/delivery19/evidence/`。

`endurance/h3/final.json` 中 `9292a9b2` 为 30,579.5 秒，`endurance/h4/final.json` 中 `ed64ddcb` 为 28,808.9 秒。它们从上级 `evidence/` 目录查找。两次都早于当前版本，不能当作 `ac953c46` 的稳定性结论。
