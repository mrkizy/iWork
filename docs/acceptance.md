# iWork ADE 验收记录

**未通过最终验收，重构分支保留，未合入或推送 main。** 截至 2027 年 1 月 1 日，最后一次完整逐项独立核对中，编号需求通过 44/48，最终验收通过 11/16。用户追加的「直接在输入框选择厂商和模型」单列通过。

| 版本 | 代码与安装包 | 能证明什么 |
| --- | --- | --- |
| [第十一轮独立验收](evidence/round11.md) | `0850c43de0d259fd9595339fb18b04466032c0e3`，Git 分支 `ade-audited-0850c43d`。应用在 `target/delivery20/` | 本页所有逐项判定、离线图表、主轮截图和操作记录均对应这一提交 |
| [后续修复与补测](evidence/supplement.md) | `6cd483f90e1be442175da94a55c65973bc6e1971`，Git 分支 `ade-check-reader`。应用在 `target/delivery20/supplement/` | 复测了长日志、确认信、验证方法、输入框与显示问题。独立报告仍发现一处摘要边界错误 |
| [最新试用包](evidence/supplement.md) | `361efd2defac6ffb3da58ee3da398467212f3027`，Git 分支 `ade-output-tail`。应用在 `target/delivery20/latest/` | 工作区为此版加交付文档。修复 UTF-8 摘要边界。补丁和最新版均没有在同一提交完成全项复跑，不能继承第一行的通过数 |

唯一判据是[用户提供的重构需求](requirements/iwork-ade.md)。原件和仓库副本 SHA-256 均为 `304eb2acffc34e65409749194e943df543bad1544af63b5145dab06401bce0d7`。旧基线只验证重构需求保留的部分。`main` 与回退标签 `before-ade-20261231` 仍指向 `c25ae20fa3606bcb0aac762d741da4da806e705e`。

| 范围 | 条数 | 通过 | 未通过 | 缺证 | 受阻 |
| --- | --- | --- | --- | --- | --- |
| 编号需求 | 48 | 44 | 2 | 0 | 2 |
| 最终验收 | 16 | 11 | 3 | 0 | 2 |
| 产品意图 | 8 | 3 | 2 | 1 | 2 |
| 旧基线保留项 | 12 | 8 | 2 | 2 | 0 |
| 范围核对 | 2 | 1 | 1 | 0 | 0 |
| 用户追加 | 1 | 1 | 0 | 0 | 0 |

各范围分别计数，同一限制可能影响多条。**未通过**表示有实测差异、超限或缺少规定时长。**缺证**表示本轮材料不足以判定。**受阻**表示需要外部登录、权限或运行条件。三种情况都阻止发布。独立原表 86 条，另加 1 条用户增补。`checks.json` 中 230 个原始核对有 217 个匹配，未匹配的 13 个保留初次记录，复查理由见独立报告。

## 阻止发布的五项最终条件

1. **功能 4**　Claude Code 2.1.358 没有登录。同根内 Claude Code 与 Codex 各自交付子任务尚未实跑。需可用的原厂账号和额度。
2. **数据 4**　同版并发窗口完成 22 个真实开发任务，另有一个大差异任务。首末有效样本相隔 2 小时 32 分 32.67 秒，未满 8 小时。其他轮次、窗口和提交的时长均不计入。
3. **数据 5**　500 个节点连续缩放的五组帧间隔 P95 为 49、42、20、28、79 毫秒，均超过 16.7 毫秒。重开有超限，4 路与 16 路真实负载下的可见帧、输入和输出到像素还缺完整证据。
4. **厂商 1**　相同工作目录内，iWork 相对直接运行 ACP 仅多出五个协作工具。与终端交互版和命令版对照时仍有工具、技能或插件差异，原厂记忆的实际位置也未证实。需要同目录再次证明原样保留，不能靠改用户配置、屏蔽终端能力或模拟厂商来消除差异。
5. **工程 1**　两平台本机检查有记录。GitHub HTTPS 凭据不可用，SSH 公钥也未获授权，缺同一提交在托管 macOS 和 Linux CI 的成功回执。未执行实际远程写入。

补充检查还发现了失败三次后拒绝继续时计数未清零、验证命令被解析为链接、长检查输出丢失开头、流式文本重新解析和提示遮住添加附件按钮等问题。后续处理见[按问题复查](evidence/supplement.md)。保留基线 AC19、AC33 等证据缺口见下表。

## 离线复核

解压整包后，打开 `target/delivery20/iWork-ADE-acceptance-0850c43d.html` 查询条款、图表、操作和截图。点「输入框实测」可沿 10 个节点检查切换、排队、退回和合入。以下命令从解压后的 `iWork-ADE/` 执行。

```bash
cd target/delivery20
shasum -a 256 -c SHA256SUMS
python3 -I -B verify-supplements.py
cd evidence/round11
python3 checks/verify-evidence.py
python3 checks/verify-evidence.py --case 输入框选择
python3 checks/verify-evidence.py --case R-6
python3 checks/verify-evidence.py --step model20 35
python3 independent/scripts/report/offline.py .
python3 independent/evidence/retry20/verify_offline.py retry20
python3 checks/verify-evidence.py --require-pass
```

校验器只用 Python 3 标准库。默认返回 0 说明档案对应，最后一条要求验收通过，本轮应返回 1。校验错误或无效查询返回 2。检查不能代替重跑。`checks/verify-selftest.jsonl` 收录正常查询、损坏清单、步骤、安装包和截图的反例。

## 证据索引

- 本页短路径以 `target/delivery20/evidence/round11/` 为基准。`independent/evidence/upgrade20/` 下的 `round11.md` 是独立原报告，`closeout20.json` 记录结论。该目录的文件可直接按短名查找。`current-version.tsv` 标明亲测和旁证，`tests-by-id.tsv` 映射 48 条自动化入口，`checks-by-clause.tsv` 保留各断言的结果，`ui-index.tsv` 逐区间记录步骤和摘要。
- 表内无前缀的数字对应 `upgrade20`。`blank`、`load` 分别对应 `blank20`、`load20`。独立补测 `retry20` 见 `independent/evidence/retry20/report.md`。其他操作记录、宿主测试和启动性能的复核方法见[本轮实包记录](evidence/round11.md)。
- 每窗 `steps.tsv` 保留操作与原回执的 SHA-256，`rendered.jsonl` 和 `controls.jsonl` 按步骤查文字与控件。`steps/` 有原始截图。交付时排除用户数据目录、登录文件、厂商会话和输入控件的内部值。独立材料的交付映射见 `independent/source.json`。
- 测试入口能定位到一次自动化检查。条款判定还包括实包、厂商和操作行为。例如 R-6 的单项自动化通过，因原厂工具差异仍判整体未通过。

## 输入框增补

| 条款 | 结论 | 判据 | 证据与边界 |
| --- | --- | --- | --- |
| 输入框选择 | 通过 | 输入框直接选择厂商和模型 | 默认 Claude Code 未登录。先按回车无新任务，直接从总入口选择 Codex 和 gpt-6.1-sol，分派与新任务的实际模型一致。任务框锁定厂商，改 gpt-6.2-sol 后下回合生效。总入口用前一模型追加未覆盖任务，三次交付仍在同一任务。文字、附件、三处未发送内容、全局默认和一键明确选择均已核对。<br>见 blank 22–79、blank 82–128、blank 129–161、blank 163–204、blank 464–485、3–14、blank/composer-state.jsonl、blank/composer-drafts.jsonl、checks-button.json、composer-geometry.json |

`model20` 的第 18、22、35、45、48、59、67、77、80 和 88 步另由开发侧实跑。`checks/composer.json` 对照模型、任务和交付。同一任务在创建后锁定厂商，下一回合可改模型。在总入口选厂商和模型无需打开设置。

## 十六项最终验收

| 条款 | 结论 | 判据 | 证据与边界 |
| --- | --- | --- | --- |
| 功能 1 | 通过 | 无项目时提示，添加测试仓库后单发请求自动创建并启动。 | 第一次仅提示先添加项目。具有可用仓库后，单发开发想法，无项目选择、建会话、设置步骤。逐项核对自动建成的任务编号、模型和第一轮结果。<br>见 blank 1–15、blank 22–59、blank 61–79、317–325、447–450 |
| 功能 2 | 通过 | 十任务同时存在，五类信全部操作只经 UI，核对任务续跑。 | 第 586 步同时有 14 个未结束根任务，含子任务共 24 个未结束任务。27 次操作前和持久化前最少 14 项未结束任务。14 种处理方式各有一例同时具备至少十个未结束根任务。分别核对文字、附言、选项、同意、不同意、部分开子项、全开、两种通过、退回、只读及发送后的对应任务。<br>见 460–474、585–679、876–886、891–931、1032–1033、inbox-27.json、ledger-coverage.json |
| 功能 3 | 通过 | 同一封十个议题，单击拆分，一对一回收所有成果及执行记录。 | 一次点击开十项，一项一个仓储函数。各有不同交付摘要、检查及父分支合并，逐项打开原始执行记录。目标分支合入前后均用 1,825 条独立样本和 51 条自测核验。<br>见 460–491、1035–1063、1637–1706、ledger-coverage.json、ten-console.log、ten-post.log |
| 功能 4 | 受阻 | 同根各有至少一个 Claude 和 Codex 子任务各自交付，CLI 未登录记受阻。 | Claude Code 2.1.358 已安装，界面与终端均提示需登录。未尝试登录或改用替身，十项均由真实 Codex 完成，无法构成双厂商同根。<br>见 16、blank 24–38、blank 392–397、preflight.json、probe20/status |
| 功能 5 | 通过 | 全程无权限请求，单独验证厂商剩余权限请求自动处理。 | 可运行的真实 Codex 任务从启动至交付未出现用户权限询问。计划及表单是业务提问。每个实发连接均在 Prompt 前见 FullAccess 和 Confirmed。原厂其余许可的自动回应另核源码和测试，Claude Code 无账号限制仍记在 R-5 及功能 4。<br>见 16、blank 24–187、blank 549–749、load 16–159、load 162–454、contract-receipts.json、retained-stack.tsv |
| 数据 1 | 通过 | 同文件同一行冲突、原状态保留、失败退回、后续双值合并。 | 两个分支并行修改同一行。冲突时父工作树有过渡标记，父分支未前移。回退后子任务收到文件清单，重新执行并保留 coral 与 navy。原先更严的工作树观测仍列为未匹配。<br>见 1096–1100、1255–1274、watch-weave.jsonl、weave-transient.json、Weave20.jsonl |
| 数据 2 | 通过 | 每个状态强制重启，检查任务、信件、答复和副作用不丢、不重放。 | 三次真实后台强杀。按断点前最后事件合计覆盖九种任务状态，含运行中检查、暂停表单、排队、等子项、取消中和失败。续接及放弃在 UI 进行。回放与持久化投影相等。补证另测同时答复、同时合入和普通问卷切断。<br>见 255–292、494–530、1984–2009、2092–2104、2185–2210、2236–2288、interruptions-check.json、external-evidence.json、supplement.json |
| 数据 3 | 通过 | 含旧审批和助手的库副本两次迁移，对照备份与历史，未完成会话由 UI 唤醒新工作区。 | 旧版合成库含助手、未决审批、人工执行、草稿和私聊。15 份旧事件摘要与备份相符。迁入两个根任务，一项待续接、一项结束，私聊只读。重复启动迁移次数仍为一，未新建工作区。另一副本续接并回退复验。<br>见 1–14、812–838、initial.txt、settled.txt、upgrade/upgrade20-pre、upgrade/upgrade20-rollback、supplement.json |
| 数据 4 | 未通过 | 长测连续 8 小时且十个真实开发任务，非人工修库，逐次检查后台及 UI 连接、关键 ID 和代码。 | 4 与 16 并发加两项候补，共 22 项真实开发任务，另有一项大型差异。单一实例从首个有效样本到末个为 2 小时 32 分 32.67 秒，7,274 次进程及连接样本符合。未满 8 小时，不与其他宿主、提交或前序轮次相加。<br>见 load 15–161、load 162–454、load 455–463、load20/group00/samples.jsonl、continuity.json、reconciliation/load20/report.json |
| 数据 5 | 未通过 | 旧基线 14 与 500 节点缩放 P95，分别核对 4、16 并发，记录长时内存与逐项阈值。 | 500 节点五组缩放实测 P95 为 49、42、28、20、79 毫秒，均高于 16.7 毫秒。4 和 16 路真实任务在锁屏窗口进行，可见帧、按键和输出到像素的并发指标缺证。连续运行 8 小时内存增长未证。<br>见 load 50–128、load 265–349、performance-audit.json、metrics-external.json、continuity.json、performance11.md |
| 厂商 1 | 未通过 | 原厂同目录工具、MCP、技能、插件、记忆位置相同，增量只有 iwork。 | 同一任务工作树中，iWork 对裸 ACP 仅多五个工具，对终端存在多项差异。公开名称只能反推一部分 MCP，未证明记忆位置。保留初试拒答、超时、补测及四方完整差集。<br>见 1090、1521、1578、1582–1611、four-way.json、public-receipts-recheck.json、metadata.json、terminal-flags.json |
| 厂商 2 | 通过 | 原生子代理与后台命令完成前不算停止，以 begin/end 和任务状态时间交叉验证。 | 真实 Codex 子代理执行 62 秒，后台命令执行 100 秒。前后比对进程标记及 UI，结束前未进入停下或待验收。原厂子代理没有另建 iWork 任务。仅限实测的 Codex。<br>见 1751–1768、1794–1822、1847–1849、1912–1932、lifecycle.jsonl、watch-ramp-railing.jsonl、watch-skiprope-bell-knoll.jsonl |
| 厂商 3 | 通过 | 全程无 iWork 对用户与仓库厂商配置写入，仅记录不含凭据的元数据。 | 2027-01-01T06:22:43.858+00:00 至 2027-01-01T09:09:20.281+00:00。三窗均在监测区间，指定用户及仓库非凭据配置的既有元数据不变。只出现预置 AGENTS.md 和测试技能的工作树副本，Git 条目一致。配置内容及凭据均未采集。扫描间短命新对象不能绝对排除。<br>见 config-checks.json、审计 vendor-io.json、audit20/monitor/accept20-whole/scope.json、audit20/monitor/accept20-whole/changes.jsonl |
| 工程 1 | 受阻 | 同一提交下全部检查、本地和 macOS/Linux CI 及许可证记录。 | 验收方另核固定对象的格式、测试名和两端回执。本地 macOS 与 Ubuntu 全量 Rust 分别 633 与 599 项，Web 各 331 项。进程与客户端另跑，延迟测试另核。未取得本提交在托管平台两套 CI 的成功记录。<br>见 gates20.json、named-test-runs.json、tests-by-id.tsv、mac/checks20、mac/lint20、linux/static20、checks/ext20.json |
| 工程 2 | 通过 | 已删除模块和逻辑应仅存在旧解码兼容，审计发布包目录与界面、给定的静态检查日志。 | 246 份源码和构建相关文件逐份核过。243 个旧能力目标路径均已删除。逐项查旧词、界面动作、148 条协议入口、两种发布包及三窗 4,191 页回执，未见旧审批档位、沙箱、产品助手、自建记忆或自动审查可执行路径。旧解码和迁移单列。<br>见 engineering-audit.json、审计 production-audit.tsv、legacy-disposition.tsv、route-checks.tsv、proto-routes.tsv、package-evidence.json、rendered-context.json |
| 工程 3 | 通过 | 全新安装与升级各一套隔离宿主，验证安装产物、登录私密边界和可用性。 | 独立操作解包后的 macOS 正式二进制，空白和旧库副本均可用。三窗应用各 10,110 份文件，仅 Info.plist 的 bundle ID 有意区分。Ubuntu 安装后脚本和文件摘要另核。正式 ZIP 未经宿主改写。<br>见 blank 1–15、blank 24–79、1–14、812–838、审计 host-equivalence.json、审计 delivery-match.json、linux/clean-install20.jsonl、upgrade/upgrade20-rollback |

## 四十八条编号需求

### 总入口

| 编号 | 判定 | 用例和自动化入口 | 实测与定位 |
| --- | --- | --- | --- |
| O-1 | 通过 | 想法入口空项目与唯一区域<br>`o1_o5_reception_does_not_block_or_invent_a_project` | 无项目时提示添加。已有项目时从首屏输入、附文件并发送，自动建立任务。默认厂商未登录时需明确选择 Codex，无需开对话或进入设置。<br>见 blank 1–15、blank 24–59、1–14、317–325、447–450 |
| O-2 | 通过 | 明确归属及改归属<br>`o2_o3_o6_o7_receipt_restores_original_limits_index_and_relinks` | 分别见新建、追加和派生回执。改归属时先确认旧工作区保留，Paper20 原任务取消，Bridge20 新任务和旧任务双向关联。原有 lag.note 留在旧目录。<br>见 447–450、1366–1414、1415–1468、1469–1512、lag.jsonl |
| O-3 | 通过 | 逐字原话和背景<br>`o2_o3_o6_o7_receipt_restores_original_limits_index_and_relinks` | 逐字比对提交的十项功能原话，独立背景 PARENT-0149 和附件另列。改归属后的目标和原话均与原任务一致。<br>见 317–325、449–450、1366–1368、1439–1468 |
| O-4 | 通过 | 多项目候选<br>`o4_choices_are_deferred_and_single_use` | 同名任务给出两个候选，分别是 Bridge20 与 Paper20。选择前树中无新任务。选择后只创建 Paper20 一项。<br>见 1369–1395、1398–1414 |
| O-5 | 通过 | 总入口并行接收<br>`o1_o5_reception_does_not_block_or_invent_a_project` | 开发请求派给 Parcel20。忙时仍能连续交七条独立想法，界面最高显示另有六条排队，最终七条各出现一次。开发成果位于任务工作区。<br>见 317–325、447–450、1122–1166、1298、queue-inputs.jsonl、query-queue.json |
| O-6 | 通过 | 其他项目仅索引<br>`o6_o7_waiting_query_counts_open_questions_with_no_letter_details_or_notifications` | 索引所见仅编号、项目、父项、标题、状态和目标前 200 字。第 201 字、历史和私密信件测试标记均未带入。另核跨项目改归属不搬原有改动。本项只判断 iWork 分派内容。<br>见 1071、1352–1365、1439–1468、origins/r1-source.json、审计 proto-routes.tsv |
| O-7 | 通过 | 入口查询取消重试<br>`o7_reverse_order_exclusions_and_project_qualified_targets` | 读回两行查询表和列表。否定、引文、倒序、标题含“的”或“任务”及跨项目重名时，只有明确授权的对象取消。Quartz20 路径恢复后单纯查询不变更状态，明确重试才执行并交付 FERRY-477。<br>见 1106–1171、1298–1301、2028–2037、2059–2081、2105–2126、query-queue.json |
| O-8 | 通过 | 跨应用快捷键<br>`linux/file20/native.jsonl` | Ubuntu 的 iWork-Shortcut-Control 外部窗口转入已打开的 iWork，快捷键后输入 O8-CROSS-APP-629。未将 macOS 锁屏上的可访问性结果计作跨应用唤起。<br>见 16、linux/file20/native.jsonl、supplement.json |

### 收件箱

| 编号 | 判定 | 用例和自动化入口 | 实测与定位 |
| --- | --- | --- | --- |
| I-1 | 通过 | 双栏正文与回复<br>[`desktop.test.tsx`](../client/src/ade/desktop.test.tsx#L70) | 左侧待答复列表，右侧正文、附件和处理控件。五类信均可原页处理，跳详情只用于另验联动。<br>见 585–594、596–619、623–635、642–652、659–679 |
| I-2 | 通过 | 五类信全部操作<br>`i2_i6_i7_multiple_answers_are_batched_and_notices_never_block` | 第 586 步有 24 个未结束任务，其中 14 个根任务。选择可单选附言或纯文字，确认可同意、不同意或纯文字，议题可部分、全部或纯文字。代码验收两种通过均实操，非代码可通过，两种都退回，空意见受拒。通知仅可标为已读。<br>见 460–474、585–679、876–886、891–931、1032–1033、ledger-coverage.json |
| I-3 | 通过 | 中断续接<br>`i3_i5_r6_unanswered_original_form_survives_recovery_and_wakes_once` | 第一处强杀后通过收件箱继续两项，另放弃一项，后者没有再次执行。旧样本本窗保持只读，另一同版副本在界面续接，第一轮取回 MIGRATED-81342，换模型后再次交付并合入。<br>见 255–292、494–530、812–838、interruptions-check.json、resume20/first-model.txt、resume20/second-model.txt |
| I-4 | 通过 | 缺字段不送达<br>`r1_i4_reject_invalid_batch_and_letter_without_side_effects` | 漏填 impact 的来信被以 INVALID_ARGUMENT 退回，工具执行记录含缺项名称，收件箱没有对应标题。缺派生原因的混合批次同样未部分落地。<br>见 585–586、636–638、1307、1319、1321–1326 |
| I-5 | 通过 | 原任务续跑与去重<br>`i5_failed_write_is_atomic_and_duplicate_returns_same_receipt_after_reboot` | 原任务收到选项、附言及附件。续接与排队后各观察到一次探针，双确认带回 SPRING-683 和 RIVER-392。双窗口抢答与合入各只成功一次，另一端能读到冲突。旁证中两封答复均为 system，投递编号不变。<br>见 73–92、255–292、494–530、891–931、1032、2236–2288、protocol-cross.json、letters20/inputs.json、external-evidence.json |
| I-6 | 通过 | 进度留在执行记录<br>`i2_i6_i7_multiple_answers_are_batched_and_notices_never_block` | 执行和子代理进度在执行记录中。重放的信件仅包含规定类型、原生表单及续接。<br>见 585–586、1040–1042、1751–1768、1815–1822、reconciliation/upgrade20/letters.jsonl |
| I-7 | 通过 | 旧信优先与筛选<br>`i2_i6_i7_multiple_answers_are_batched_and_notices_never_block` | 默认按创建时间显示待答复。筛到两封选择信，已答信可在全部中找回。通知读前读后待答复数不变。末次有四封确认和一封续接。<br>见 585–594、612–616、2292–2293 |
| I-8 | 通过 | 信件和节点互跳<br>`checks-diagnostic.json / I8_A2_both` | 从收到的信点击“查看任务树”定位节点。插话后从节点内的信件入口返回原信并答复，关联关系可见。<br>见 680–704、1637–1706 |
| I-9 | 通过 | 交付证据预览<br>[`evidence.test.tsx`](../client/src/ade/evidence.test.tsx#L22) | 验收信中有差异、检查、验证、遗留和 proof.png。可展开 Q005 相关内容并放大、缩小截图。另验无检查及中断后的检查结果。<br>见 663–679、1040–1044、2092–2104 |
| I-10 | 通过 | 连续键盘操作<br>[`desktop.test.tsx`](../client/src/ade/desktop.test.tsx#L70) | 焦点移开后按上下键在两封选择信之间切换，数字 2 选项，R 聚焦，输入附言并以快捷键发出。下一封仅以文字快捷发送。<br>见 596–619 |

### 任务树

| 编号 | 判定 | 用例和自动化入口 | 实测与定位 |
| --- | --- | --- | --- |
| T-1 | 通过 | 树的缩放折叠搜索<br>[`canvas.test.tsx`](../client/src/ade/canvas.test.tsx#L6) | 十个子节点的横坐标均在父节点右侧，缩放至 50%。折叠后搜索 heaviest 并定位到视口内，另展开五层链。五百节点的帧时另判。<br>见 463–491、1287–1293、1331–1348 |
| T-2 | 通过 | 节点实时栏位<br>[`desktop.test.tsx`](../client/src/ade/desktop.test.tsx#L118) | 核对节点标题、状态、厂商、项目、待答复数及子任务从 0/10 到 10/10。最终根列表 46 项，和包含子任务的 68 条记录口径分开。<br>见 463–474、1035–1039、1056–1063、1292–1293、2295–2296 |
| T-3 | 通过 | 人工与工具派生深度<br>`t3_t4_depth_five_and_minimal_inheritance` | 人工漏填原因受拒，填写后保存。工具链展开至第 5 层，第 6 层返回 INVALID_ARGUMENT。前置取消引发两封确认，分别取消后继和放行后继。首次缩放时第 4 层仍折叠，展开后复核。<br>见 1327–1348、1487–1512、blank 887–914、blank 945–992 |
| T-4 | 通过 | 上下文精简继承<br>`t3_t4_depth_five_and_minimal_inheritance` | 逐一打开十个已完成节点，核对本项目标、背景和原始执行记录。父标记 PARENT-0149 与其余保留测试串未复制过去。已结束节点不能继续插话。<br>见 487、1637–1706、closed-children.json |
| T-5 | 通过 | 工作区独立<br>`t5_t7_t8_parallel_edits_survive_conflict_and_can_be_resubmitted` | 仓储十项的早期快照未同时拍到四个目录。停机重放和 Git 父链核到十个不同工作区与分支，四个回合交叠 31.612 秒。压力两组同时在场的 4 和 16 个未合入分支另有实拍清单，用户目标未提前前移。<br>见 463–491、1096–1100、load 16–49、load 162–264、ledger-coverage.json、load20/group04/branch-held.json、load20/group16/branch-held.json |
| T-6 | 通过 | 十项议题拆分<br>`t6_t7_i5_ten_topics_return_in_one_message_and_reply_only_once` | 一封议题信，只点击一次“全部开成子任务”。回复记录中十项全选，返回十个不同编号，树中出现十个直接子节点。<br>见 460–491、ledger-coverage.json |
| T-7 | 通过 | 子任务交回<br>`t7_no_unchecked_child_edits_are_lost_or_sent_to_parent` | 父任务收到全部十项的结论、改动与遗留。十个交付分别作为十个双亲合并的第二亲本。目标合入前后每次均通过 1,825 项独立校验和 51 项任务自测，清理后只余主工作区和主分支。<br>见 1035–1063、1637–1706、ledger-coverage.json、ten-console.log、ten-post.log、Parcel20.jsonl |
| T-8 | 通过 | 相同行冲突恢复<br>`t5_t7_t8_parallel_edits_survive_conflict_and_can_be_resubmitted` | 同一行的 coral、navy 独立写入。合并失败后点名冲突文件，子任务重新执行并保留两者。合并中父工作树曾短暂出现冲突标记，故更强的观察断言未匹配。父分支 70ed3d5 未前移，回退完成后才重试，符合分支恢复判据。<br>见 1096–1100、1255–1274、watch-weave.jsonl、weave-transient.json、Weave20.jsonl |
| T-9 | 通过 | 目标分支合入<br>`t9_captured_root_ignores_dirty_files_and_rejects_concurrent_target_changes` | 保留未合入改动，取消延后合入后目标不动，再同意才重查合入。脏目标未覆盖，目标先前移时重查再合入。强杀自动检查使首次交付失败，重试校验后才进入验收。双窗同时合入只有一条新合并。<br>见 876–886、1048–1063、1268–1282、1984–2009、2092–2104、blank 1036–1068、checks-weave.jsonl、external-evidence.json |
| T-10 | 通过 | 整树取消并保留改动<br>`t10_t11_prerequisite_failure_and_cancellation_keep_finished_children` | 取消框列出两个未结束子项、合计三个，取消后三个任务均结束，信已撤回。三级联工作区及两个运行中任务的代码保留，bell 和 knoll 进程停止。<br>见 2044–2058、2185–2210、Paper20.jsonl、watch-skiprope-bell-knoll.jsonl |
| T-11 | 通过 | 跨项目单独验收<br>`checks-links.json / T11_separate` | 节点标出 Blink20 跨项目子项并独立收验收信。合入后仅 Blink20 有 link.py，Bridge20 无此文件，父任务收到跨项目与本项目结果。<br>见 1487–1512、1830–1837、1856–1871、Blink20.jsonl、Bridge20.jsonl |
| T-12 | 通过 | 用量合计<br>[`desktop.test.tsx`](../client/src/ade/desktop.test.tsx#L118) | 界面显示父任务自身 193.1k、合计 1.8M。持久化精确数为 193,097 和 1,751,382，逐项输入加输出相等。展示有舍入，不把展示值当成精确计费。<br>见 1292–1293、ledger-coverage.json usage |
| T-13 | 通过 | 任务详情和插话<br>`ade::signals::tests::t13_a4_interjections_follow_visible_output_even_after_reopen` | 目标、信件、改动、交付和记录均可达。后台尚未完成时插两条更正，K-251 和 K-876 依序出现在下一轮。原交付保留并说明原因，新交付写明圆角扶手。旁证切页时流式前缀仍只出现一次。<br>见 680–704、1794–1822、1912–1932、1637–1706、dispatch20/run |

### 执行环境

| 编号 | 判定 | 用例和自动化入口 | 实测与定位 |
| --- | --- | --- | --- |
| R-1 | 通过 | 工具权限和原子批量<br>`r1_r2_bound_catalog_and_no_forged_caller` | 普通任务只有五个 iWork 工具。别的任务及其信件读写受拒，自己发的信可以撤回，未处理信时提交受拒，有坏项的整批派生未建子项。原断言只接受等号，原厂回执用冒号，已逐条对照。<br>见 1064–1073、1302–1326、four-way.json、审计 route-checks.tsv |
| R-2 | 通过 | 追加提示词边界<br>`ade::contract::tests::r2_r5_r7_contract_trace_is_structural` | 默认任务追加词 236 字，内容限协作工具和使用说明。501 字拒绝，500 字实发，恢复默认可用。所有实发会话采用 append。最初检查错误地限定每条连接只能发一条消息，详见协议复核。<br>见 16、299–316、blank 397–414、blank 426–463、protocol-cross.json、contract-receipts.json |
| R-3 | 通过 | 默认与边界并发<br>`r3_next_turn_rejoins_at_the_tail_of_the_ready_queue` | 默认 4，0 和 17 受拒。上限 1 时已回复任务先于两项新建任务，后两项保持先后顺序，总入口仍响应。独立的 4、16 组达到设定并发，多出一项先排队。<br>见 16、blank 398–414、blank 1188–1452、load 16–159、load 162–454、priority-order.json、independent-load.json |
| R-4 | 通过 | 待答复释放执行名额<br>`r3_r4_woken_task_precedes_new_and_forms_return_slots` | 上限 1 时，原生表单及普通确认信均让出名额。答复期间有其他任务运行时先排队，激活后再校验。普通信重放峰值 1，等待校验和执行回合不重复占位。<br>见 159–163、208–258、494–530、blank 1188–1452、priority-order.json |
| R-5 | 受阻 | 完全权限<br>`ade::mcp::r5_select_once_without_changing_future_permissions` | 实测 Codex 三窗共 168 个发消息的连接，包含 63 个续接。全部先完全授权并确认，未见权限询问或权限档位。两条多出的消息均紧随用户“不回答”。Claude Code 未登录，无法验证其会话与复用权限。<br>见 16、73–92、blank 392–397、protocol-cross.json、审计 route-checks.tsv 和 rendered-context.json |
| R-6 | 未通过 | 厂商能力保留<br>`ade::updates::lifecycle_tests::r6_idle_before_background_terminal_exit_is_not_turn_completion` | 子代理运行 62 秒，后台命令运行 100 秒，结束前保持执行中。一次性时钟、单独 /plan 后续接、同步与异步提问、空答及选择附言均复核。交互终端有 12 个本次 ACP 未提供的 codex_tui 工具，终端还报告额外插件和技能，不能判定全部原样。未建持久日程。Claude Code 未登录。<br>见 70–156、232–292、1751–1768、1794–1822、1847–1849、1912–1932、blank 507–542、blank 559–749、blank 1098–1187、four-way.json |
| R-7 | 通过 | 默认模型和报告<br>`ade::tests::r5_r7_only_set_the_mode_by_default_and_pass_explicit_choices` | 168 个实发连接中 160 个没有 Model，165 个没有 Effort。未指定时展示 Codex 报告的模型，项目默认可继承，显式切换下轮显示 gpt-6.1-sol 和 low。未登录厂商的实际会话不在样本内。<br>见 705–718、839–947、blank 214–228、blank 269–274、protocol-cross.json、contract-receipts.json |

### 厂商接入

| 编号 | 判定 | 用例和自动化入口 | 实测与定位 |
| --- | --- | --- | --- |
| V-1 | 通过 | 版本、身份与禁选<br>`ade::provider::v1_versions_are_numeric_and_follow_the_wire_minimum` | 终端与界面版本相符。Claude Code 2.1.358 显示需登录并禁选，Codex 0.180.0 可选。重新检测有明确回执。没有读取登录凭据或尝试登录。<br>见 15–18、blank 24–38、blank 391–397、preflight.json |
| V-2 | 受阻 | 双厂商 ACP 实跑<br>`ade::updates::lifecycle_tests::v2_r6_preserves_message_identity_but_not_prior_session_replay` | 两个包中的 codex-acp 2.18.0、claude-agent-acp 0.120.1 与锁定清单比对，核对共用客户端和原厂入口。Codex 新建、流式、取消、续接、用量都有实证。Claude Code 无账号，不能完成双厂商实跑。<br>见 16、713–716、1751–1768、2185–2210、origins/host-build.json、protocol-cross.json、审计 package-evidence.json |
| V-3 | 未通过 | 终端环境对照<br>`checks-diagnostic.json / V3_terminal_only_iwork` | 同工作树，iWork 比裸 ACP 只多五个协作工具。终端 exec 另有插件和技能 visualize，而 iWork 多两个插件安装函数。TUI 有独立的 12 个工具，iWork 又多三个 goals 工具。公开功能清单无法证明实际记忆位置。先前输入被拒或超时的记录一并保留。<br>见 1090、1521、1578、1582–1611、four-way.json、comparison.json、public-receipts-recheck.json、terminal-flags.json、metadata.json |
| V-4 | 通过 | 绑定厂商改模型<br>`v4_migrated_task_can_choose_a_vendor_only_until_the_first_new_turn` | 执行后厂商锁定。通过任务框切换同厂模型，已完成回合仍显示原值，下一轮报告新模型。随后经总入口以另一模型追加，没有覆盖任务绑定。<br>见 705–718、839–947、blank 79–84、blank 123–161、blank/composer-rounds.json、model20/task.run |

### 项目与通用能力

| 编号 | 判定 | 用例和自动化入口 | 实测与定位 |
| --- | --- | --- | --- |
| A-1 | 通过 | 完整项目操作<br>`clone_reports_strictly_increasing_progress_ending_at_100` | 实测无 Git 初始化、新建、克隆本地测试仓库、别名和子目录处理、置顶、移动后重定位、移除与重新加入。初次断言取样早于订阅，稳定后工作区与历史均核到。<br>见 blank 3–15、blank 205–228、blank 275–289、blank 358–394、blank 1453–1588、blank/BlankLeafMoved20.jsonl |
| A-2 | 通过 | 三处附件传递<br>`a2_file_limit_is_inclusive_and_corruption_is_reported` | 总入口、回信和插话都可附图片和文本。模型回读 PINE 48319 及两份不同文本的核验码。四次文件与落盘摘要一致，20 MiB 可附，多一字节发送前被拒。Ubuntu 补验拖入、选择、粘贴。<br>见 317–325、449–462、680–704、926、blank 418–422、attachment-proof.json、linux/file20/files.jsonl |
| A-3 | 通过 | 配额模型降级<br>`ade::updates::tests::a3_only_meter_percentages_survive` | Claude Code 无登录时模型和额度均为破折号。Codex 展示实际模型、可用列表和短周期剩余额度，输入框可选择。<br>见 16、blank 391–397、blank/composer-state.jsonl |
| A-4 | 通过 | 历史检索导出删除<br>`a4_history_cursor_is_exclusive_ordered_and_scoped_to_one_task` | 旧任务和私聊均可检索，私聊无法编辑。独立样本删除前后目标代码不变。同版导出 210 字节。另核实施侧删除前后的厂商本次会话及仓库元数据，未合入分支和工作树保留。<br>见 812–838、852–869、blank 294–314、blank 340–357、linux/file20/native.jsonl、alive20/history-before.json、alive20/history-unmerged-after.json |
| A-5 | 通过 | 手动创建<br>`checks-diagnostic.json / A5_title_limits` | 人工选择项目、厂商、代码标记、标题与目标。标题 1 和 60 字可用，超界和空目标受拒。代码与非代码任务均核对了专用工作区路径。<br>见 35–64、326–446、blank 230–246、blank 303–314、manual.jsonl、ledger-coverage.json |
| A-6 | 通过 | 提醒与应用角标<br>`linux/notice20/notice-check.jsonl` | 本机界面通知不计待答复。Ubuntu 实际桌面记录一条系统提醒，随逐封处理，应用角标由 4 依次降为 0。未在锁屏 macOS 上单独证明系统通知。<br>见 585–594、linux/notice20/notice-check.jsonl、linux/notice20/notice-0.png、linux/notice20/notice-4.png |

## 八条产品意图

| 条款 | 结论 | 判据 | 证据与边界 |
| --- | --- | --- | --- |
| 意图 1 | 通过 | 从唯一入口发想法，在收件箱处理决定，在树追踪演进，不能依赖隐藏会话。 | 新用户只需先登记仓库。可直接从总入口提出开发请求，收件箱答复和验收，树中查看父子关系，不经旧对话导航。<br>见 blank 1–14、blank 24–79、317–325、460–491、585–679、1035–1063 |
| 意图 2 | 通过 | 核对包内进程、协议和架构测试，复用现有可用设施，新增状态和工作区不冲突。 | 本机通信、原厂 ACP 客户端、订阅、事件和制品继续使用。新增任务、信件、交付、分支和工作区能跨进程重启恢复。单条 Markdown 渲染保留条款另列。<br>见 retained-stack.tsv、engineering-audit.json、reconciliation/upgrade20/report.json、ledger-coverage.json、1751–1768 |
| 意图 3 | 受阻 | 所有可见设置及会话不带手动或自动权限档位，无沙箱审批，完整保留厂商权限。 | 两端安装包和三套窗口均无权限选择或审批。Codex 的消息均在完全权限确认后发出。Claude Code 未登录，无法实测 bypassPermissions 的新建和续接。<br>见 16、blank 391–397、protocol-cross.json、审计 route-checks.tsv、rendered-context.json |
| 意图 4 | 未通过 | 同目录原厂工具、记忆位置、配置、技能、插件对照和后台流程实证，不得新增 iWork 自有记忆。 | iWork 与裸 ACP 的差集限于协作工具。原生终端对照却有独有工具和额外的 visualize 插件、技能。相同的记忆开关不说明实际记忆位置相同。无自建记忆入口。<br>见 1090、1521、1578、1582–1611、four-way.json、public-receipts-recheck.json、metadata.json |
| 意图 5 | 受阻 | 仅两个 ACP 适配器，原厂 CLI 版本、登录和挂载工具符合，确认没有其他厂商。 | 发布清单只指定两种 ACP 适配器，版本锁定。Codex 实际会话使用追加词。Claude Code 探测不可用，无法验证真实执行。<br>见 16、blank 24–38、protocol-cross.json、retained-stack.tsv、审计 package-evidence.json |
| 意图 6 | 通过 | 人工和派生任务直接选择厂商，执行至验收无自动审查或角色环节，核对旧代码删除。 | 任务直接选择厂商。检查命令和用户收件箱验收可见。查生产源码、前端、路由、安装包符号及全窗口回执，未见助手角色、审查模型或自动代码评审。<br>见 35–64、326–446、460–474、1035–1063、审计 scope-source.md、rendered-context.json |
| 意图 7 | 未通过 | 所有 48 条及终验均需同一最终提交，不能分批放宽。 | 三窗、同目录能力对照、样本与打包检查绑定同一提交。原厂能力差异、性能超限、时长不足、厂商登录和外部 CI 尚未消除，不满足一次全部交付。<br>见 observations-11.tsv、tests-by-id.tsv、retained.tsv、metrics-external.json、continuity.json |
| 意图 8 | 缺证 | 不同 Agent 设计步骤、留证并报告，有未通过项不可并入 main。 | 验收方未参与实现，独立设计、通过界面执行并报告。旧基线标签与 main 同指 c25ae20，独立分支 98 个提交、49 份决定。合入条件未满足，当前未合入符合门槛。无法证明每个中间提交均通过全部检查，且尚无满足全部条件后自动合入的结果。<br>见 engineering-audit.json、gates20.json、attempts.tsv、tests-by-id.tsv |

## 旧基线保留项

| 编号 | 内容 | 判定 | 证据和边界 |
| --- | --- | --- | --- |
| FR12 | 流式输出、取消和关窗继续 | 通过 | 1751–1768、1794–1822、2185–2210、supplement.json、alive20/lifecycle.jsonl、dispatch20/run。本窗核实流式记录、执行和取消。另窗关闭与真正退出期间仍有交付，后台 PID 不变，重开后可验收并合入。Ubuntu 登录自启另核 linux/startup20.jsonl。 |
| FR15 | 用量和账户状态 | 通过 | 16、1292–1293、blank 392–397、ledger-coverage.json、retained-stack.tsv。任务自身和合计分别为 193,097 与 1,751,382 tokens，界面按 k 和 M 缩写。账户额度显示当前短周期剩余比例，未登录的厂商按 A-3 显示破折号。未用缺失的额度反推账户历史总量。 |
| FR18 | 本地记录保留 | 通过 | 812–838、852–869、blank 294–314、blank 340–357、reconciliation/upgrade20/report.json、retained-stack.json、linux/file20/native.jsonl。任务和私聊记录在独立本机库，附件和差异经本机引用。可查、导出和手动删除。删除未合入样本后仓库代码、工作区和原厂会话元数据保留。以新文档限定的本机记录为范围。 |
| FR19 | 项目管理 | 通过 | blank 3–15、blank 205–289、blank 358–397、blank 1453–1588、blank/fr19.jsonl、retained-stack.tsv、linux/file20/files.jsonl。本机打开、初始化、克隆、新建、重复根、移动定位、置顶、重加和拖入均有记录。八组 AGENTS.md、REVIEW.md 与 .iwork/ 组合均正确展示。可改单次目录。旧稿全局项目目录与新文档第 386 行冲突，按后者核对。project_files.rs 第 18 行仍有旧注释。 |
| AC10 | 退出、重开、恢复 | 通过 | 255–292、1984–2009、2185–2210、interruptions-check.json、alive20/lifecycle.jsonl、resume20/second-model.txt。独立强杀后收件箱和副作用逐条核过。实施方同版补测包含真实关窗、退出客户端、无客户端时交付、原任务重开与合入。恢复后无重复调用或重复合并。 |
| AC19 | 真实并发与事件保留 | 缺证 | load 15–161、load 162–454、performance-audit.json、independent-load.json、reconciliation/load20/report.json。日常 4 路和压力 16 路均有实际执行者、额外排队、交叠期间的页面命令、全部回执和合入。锁屏使可见刷新和输入流畅性缺证，WebKit 独立进程不一定被父子树采到。 |
| AC33 | 附件传递 | 缺证 | 317–325、449–462、680–704、blank 418–422、blank 467、attachment-proof.json、linux/file20/files.jsonl、linux/file20paste/files.jsonl、checks/web-tests.json。真实厂商能读到文字和图片，20 MiB 及超一字节检查有证据，另窗核对拖入、粘贴和选择。实测 Codex 支持图片，缺真实不支持图片的原厂负向回执。client/src/ade/attachments.test.tsx 的三处提示测试只作旁证。 |
| AC34 | 项目识别与恢复 | 通过 | blank 3–15、blank 205–289、blank 358–394、blank/BlankLeafMoved20.jsonl、linux/file20/files.jsonl。选择未初始化仓库时有初始化提示。Git 初始化并首次提交，使用本机无远端测试库作克隆来源。移除并重加后能查回历史，原仓库文件不受影响。 |
| 第7章 | 进程、协议、分层与技术栈 | 未通过 | retained-stack.tsv、retained-stack.json、transport-source.tsv、transport-source.json、审计 retained-source.tsv、dispatch20/run。Rust、原厂 ACP Rust SDK 5.1.0、Unix 本机双向身份、Protobuf、16 毫秒批送、Tauri Channel、订阅恢复和有界准入均核到。保留旧稿第 204 行的文字渲染要求。当前按消息更新和虚拟化，但复杂消息变化时仍解析该消息全文，代码块直接输出，未满足 Markdown 与高亮增量计算。大型检查输出截断另见报告。 |
| 第8.3节 | 账户合规 | 通过 | 16、blank 392–397、审计 vendor-io.json、retained-stack.tsv、审计 package-evidence.json。产品标识、原厂登录方式、适配器与锁定清单一致。实际状态由 CLI 报告。未见新增代登录、凭据代管、代付或转售路径。实测只检查状态、公开能力和指定非凭据元数据。 |
| 第12章 | 持久化与投递 | 通过 | 255–292、1984–2009、2185–2210、interruptions-check.json、retained-stack.json、state-invariants.json、reconciliation/、letters20/inputs.json。投递和消费状态分别持久化。升级库有 103 条确认消费，另 1 条发送失败且消费未知。三窗事件按编号重放比对，原子投影和幂等命令可查。中断、取消及并发决定另核实机回执。不推断任意外部副作用恰好执行一次。 |
| 第14章 | 性能目标 | 未通过 | performance11.md、performance-audit.json、metrics-external.json、mac-ax-extra.json、continuity.json。500 节点五组实测缩放均超 16.7 毫秒。4、16 路能查 CPU、内存、队列、命令和吞吐，缺可见帧、输入、流式、切换和唤醒等完整并发指标。未满 8 小时。适配器和厂商进程只列读数。 |

## 范围核对

| 条款 | 结论 | 判据 | 证据与边界 |
| --- | --- | --- | --- |
| 旧基线 | 未通过 | FR12、FR15、FR18、FR19、AC10、AC19、AC33、AC34 与第 7、8.3、12、14 章逐项核对。 | 按新文档裁剪旧条目。第 7 章的增量计算及第 14 章性能尚未满足，AC19 的可见流畅性和 AC33 的真实负向路径未获证。<br>见 retained.tsv、retained-stack.tsv、performance11.md、performance-audit.json |
| 非目标 | 通过 | 不得出现额外厂商、角色/流程、自有记忆技能、MCP 管理、预览、权限档位、远程或预算能力等。 | 未见额外厂商、角色流程、任务互问、自动审查、iWork 自有记忆、MCP 管理、技能分发、运行预览、授权档位、移动远端、多人协作、预算、插件市场或仓库托管能力。无 Windows 发布件。输入框选择属用户追加。<br>见 16、blank 391–397、工程审计 scope-source.md、审计 production-audit.tsv、package-evidence.json、rendered-ui.json |

## 历史记录

[第十轮](evidence/round10.md)和[第九轮](evidence/retest.md)按各自提交查阅。历史证据保留在整包的 `target/delivery20/evidence/` 相应子目录中。旧文指向当时的打包根目录，核对时替换根目录，仍以对应轮次的清单和版本为准。
