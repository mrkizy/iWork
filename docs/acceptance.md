# iWork ADE 逐项验收

**本轮未全部通过，保留分支。** 不通过 9 项，缺证 2 项，通过 77 项。各项分别计数，同一个问题可能影响多个条款。

本轮只核对 `4d6de3c7cbbe14a73ee6e7c9fd7c8c2edc6954a4` 的实包，分支为 `ade-task-first`。主依据为[需求原文](requirements/iwork-ade.md)，另含输入框直选和原厂模型列表两项增补。[旧版验收](acceptance-11.md)与[跨版本排查](evidence/preflight-13.md)仅供追溯。

- 编号需求共 48 项，不通过 2 项，通过 46 项。
- 最终验收共 16 项，不通过 2 项，通过 14 项。
- 产品意图共 8 项，不通过 2 项，缺证 1 项，通过 5 项。
- 旧基线保留的条款共 12 项，不通过 2 项，缺证 1 项，通过 9 项。
- 范围核对共 2 项，不通过 1 项，通过 1 项。
- 用户增补共 2 项，通过 2 项。

## 阅读证据

[实屏与启动补验](evidence/screen25.md)只改判了 AC19。第 13 轮初表保存在 `target/delivery25/`，补验后逐项对照见 `target/visible25/acceptance.tsv`，64 条性能记录见 `target/visible25/screen25-start/performance-64-delta.tsv`。以下 88 项不外推到后续的收件箱修复 `da04a754` 或[历史读取修复](evidence/history25.md)。

[实包与复核方法](evidence/round13.md)说明了统计范围、原表中的临时路径与交付目录的对应关系。点击[安装及回退](delivery.md)查看用法和限制。

安装包、离线检索页和记录见交付目录 `target/delivery25/`。日志和回执路径以 `evidence/round13/` 为起点。实测操作由独立验收方设计和执行。Codex 在本机运行，Claude Code 在授权的远端 Mac 运行。每个测试项目独立于用户项目。

表中 `R` 加行号指 `engineering/rust/macos-full-25.log`，`U` 加行号指 `engineering/engineering-c/ui.log`。用下列命令查看所有相关测试、还原指定步骤，并核对安装包。条款中的无前缀操作序号来自 `upgrade25`。带 `blank` 的来自 `blank25`。每个组独立编号。自动化测试和原始记录用于复核，实际判定依据独立验收方的整组证据。

```bash
cd target/delivery25
shasum -a 256 -c SHA256SUMS
python3 -IB evidence/round13/packages.py
python3 -IB evidence/round13/verify.py
python3 -IB evidence/round13/verify.py --tests I-8
python3 -IB evidence/round13/verify.py --step test25 9
```

## 最终验收

| 编号 | 判定 | 验收项与复核位置 | 观察与边界 |
| --- | --- | --- | --- |
| 功能 1 | 通过 | 在总入口发一条消息，系统自动建好任务并开始执行，期间没有选择项目或新建对话的步骤<br>`ui/blank25.jsonl.gz` | 初装无项目时先提示添加。已有可用项目时从总入口发一条真实请求即创建并开始执行，期间无需选项目或建对话。<br>见 1–2、blank 1–13、blank 29–68、blank 170–210、357–365 |
| 功能 2 | 通过 | 10 个任务并存时，五种信件的全部操作都能在收件箱页内完成，并使对应任务继续<br>`inbox/cases.tsv` | 事件 418–1119，168 次状态投影全程共同保留 13 个非终态新根任务。五类信件的 14 个动作均在收件箱完成，后续逐一对应继续、通过、退回或已读。通知仅核已读，任务并存与同时占用名额分开。<br>见 498–884、B/proof/judgment/{ten-venues.tsv,ten-venues.json,continuous.json}<br>补核第 498 至 884 步内的 14 种操作。第 418 至 1119 号事件间共 168 次任务投影变化，同一批 13 个新建根任务始终未结束。通知从未读变为已读。见 <code>modes/continuous.json</code>。 |
| 功能 3 | 通过 | 一封含 10 个议题的信一次操作拆成 10 个子任务，成果全部回到父任务<br>`inbox/records.json` | 单击同一封信的全部开成子任务，10 个议题各建一个子项。核对分支、独立执行、十份结果和父任务收到的成果。验收前目标分支未改变。 同一条命令形成 25 个连续事件，父任务依次消费请求、答复和汇总，十份结论在同一回报中各出现一次。独立校验 1825 个输入。<br>见 495–517、1080–1103、Parcel25.jsonl、ten-console.log、B/proof/checks/ten-clean/observed.json、B/proof/judgment/ten-venues.tsv、B/proof/judgment/ten-return.json<br>第 498 步提交，事件 421 至 430 与 431 的答复属于同一条命令。第 1434 号事件的父任务记录逐字包含 10 份交付。第 682 步只选两项，第 1371 号事件包含相应两份交付。 |
| 功能 4 | 通过 | 同一个根任务里，Claude Code 和 Codex 各完成至少一个子任务<br>`vendor/dual25/C.json` | Claude 创建根和北园，Codex 在同一根下完成另一子项，Claude 续接并收齐，经界面通过。停机后只转合成库与项目，事件前缀 42→67→113 对齐。两台机器分段运行，未证明两家在同机同时运行。<br>见 R/evidence/dual25/B-verified.json、B/proof/external/joint25c-received.json、full25/research/joint25c |
| 功能 5 | 通过 | 任务从开始到交付，没有产生任何权限询问<br>`modes/short.json` | 共 20 个窗口样本、7071 个页面、249776 个控件。对照厂商请求、信件来源和可见控件，未见要求用户决定工具权限的界面。附加的 df 实例另核 437 个页面、12403 个控件，同样未发现权限询问。<br>见 B/proof/judgment/mode-closure.json、B/proof/judgment/modes-{short,long,wake,remote}.json、B/proof/rounds/load25-001.json<br>21 组共 7,508 次页面观察和 262,179 个控件。318 次 Prompt 中，1 次是同连接内点“不回答”后的系统补发，保留原始异常分类。见 <code>modes/idle-answer-trace.json</code> 和 <code>outcomes/mode-closure.json</code>。 |
| 数据 1 | 通过 | 两个任务同时改同一个文件，互不覆盖，冲突被识别、退回并解决<br>`ui/upgrade25.jsonl.gz` | 两项并行改同一文件同一行。冲突被识别并退回，父分支在失败时未推进。临时工作区曾见冲突标记，随后恢复，重交后两个值均保留。<br>见 1155–1159、1231–1244、Weave25.jsonl、B/proof/checks/settled/weave-transient.json、watch-weave.jsonl |
| 数据 2 | 通过 | 在各状态强制结束后台再启动，任务、信件和答复不丢，答复不重复执行<br>`independent/retry25-rounds.json` | 三次强杀前覆盖排队、执行、阻塞、检查、待验收、已完成、取消中、已取消及失败。恢复耗时分别约 539、497、589 ms。回放 2739 条事件，业务投影一致，未观察到重复答复或副作用。另核跨系统暂时无厂商时答复留在待发，重试后同编号消费。<br>见 reconciliation/upgrade25/{interruptions.json,report.json,transitions.jsonl,letters.jsonl}、B/proof/multi/data/race-answer.jsonl、B/proof/external/rain-confirmed.json、B/proof/checks/restored-{check,evaluation}.json |
| 数据 3 | 通过 | 含审批和助手记录的旧库能打开和迁移，重复迁移结果相同<br>`engineering/rollback/upgrade25.log` | 两份旧库分别核对原始 15 条事件、审批、助手、私聊归档、两条迁入和待续接项，原备份一致。重复启动未重复迁入。两个回退副本均由旧代码实际重开。<br>见 269–292、555–563、twin25 1–27、twin25/right 1–13、B/proof/external/rollback-confirmed.json |
| 数据 4 | 通过 | 用 iWork 完成至少 10 个真实开发任务，并连续运行 8 小时，没有数据丢失、卡死或手工修库<br>`confirm/pressure-work.tsv` | 本机同一实例完成 22 项独立工程目标及 1 项大型变更，独立对照 8580 次。第一窗内有业务，第二窗为业务结束后稳定视图，分别 480、480 个有效分钟。共 102360 个事件。两个观测时段重叠，第一段自 1 月 1 日 17:40:37 UTC 开始并覆盖全部业务。核对 100930 项原事件、100000 条原记录和 500 项原任务，均逐条相符。新增 1430 个事件，23 份任务投递均已确认消费。无断连、数据丢失、卡死或手工修库。<br>见 load25 1–4、load25 480–483、load25 476–479、load25 484–487、B/proof/judgment/{pressure-work,observed-periods,load-steps}.tsv、B/proof/judgment/{observed-eight-hours,prefix-after,pressure-evidence}.json、R/evidence/load25/continuous、reconciliation/load25/report.json、checks-server.json<br>合入证据见 <code>work/index.json</code>。运行采样及两个起点的结果见 <code>duration/index.json</code>。 |
| 数据 5 | 不通过 | 性能指标全部达标<br>`virtual/virtual25.json` | 同一提交、工况分别核定。原厂进程、适配器与客户端分列。原先桥接进程 60 MB 门槛已按需求取消。含开发时段的客户端和后台物理内存增长超过 10%。空载虚拟显示下 500 节点缩放的两次 P95 为 28 和 55 毫秒，超过 16.7 毫秒。实屏空载、4 路、16 路缩放 P95 分别为 17、19、19 毫秒。4 路切换帧时和流式显示超限。4 次保留后台重开有 3 次超过 1 秒。部分冷续接分项仍缺证。见[补验数据](evidence/screen25.md)。<br>见 B/proof/judgment/performance.tsv、B/proof/judgment/performance-inputs.json、B/proof/judgment/answer-primary.tsv、B/proof/wake-run/capacity-{04,16}.json、B/proof/judgment/observed-eight-hours.json、B/proof/idle/adapters.json、B/proof/judgment/virtual25.json、B/proof/judgment/answer-extended.tsv、B/proof/clock/<br>另见 <code>virtual/virtual25.json</code>。Ubuntu 虚拟屏的 300 次缩放有 180 帧超限，P95 为 28 毫秒。CI 只保留分位摘要，缩放 P95 为 55 毫秒。均为零并发，不能抵扣四路或十六路。 |
| 厂商 1 | 不通过 | 同一目录下，iWork 会话与终端会话加载的工具、MCP、技能、插件和记忆位置一致，只多出 iWork 协作工具<br>`independent/paired-verified.json` | 同目录两轮 Codex TUI 138 项、应用 134 项，应用缺 12 个终端工具和 visualize，另有三项非 iWork 差异。Claude 直接 -p 38 项与应用 47 项也有差异，交互版停在信任项目页。原厂裸 ACP 均更接近应用，但不能替代终端。记忆位置与全部有效设置无可核实证据。<br>见 814、1129、1463–1540、1732–1739、four-way.json、B/proof/vendor/paired-verified.json、B/proof/external/echo-verified.json |
| 厂商 2 | 通过 | 厂商的子代理和后台任务可用，它们结束前任务不会被判为停下<br>`independent/echo-verified.json` | 两家真实子代理和后台命令均可用。Claude 两项在活动数归零后约 935 与 1317 毫秒自然恢复，均单回合交付，未被提前催交。<br>见 1598–1666、B/proof/external/echo-chains.json、B/proof/external/echo-verified.json、lifecycle.jsonl |
| 厂商 3 | 通过 | 跑完全部流程后，用户和仓库里的厂商配置文件没有被 iWork 改动<br>`independent/source/vendor-io.json` | 本机逐项核对 12 个窗口时段及额外受托观察。只查指定非凭据文件的元数据和通知，未打开配置正文。本机 10 个属性通知与 4 个工作区文件首次出现均已核到旧快照或新检出。两处远端观察各见一条变化，来自同一合成工作区在原厂首次会话打开前检出 134 字节的 CLAUDE.md。逐字重建夹具 Git 树及文件对象，与四份工作区快照和停机后的提交、时间、哈希一致。原始变化保留。独立附加 df 观察无未解释项。指定范围内未发现产品改写。<br>见 B/proof/judgment/monitors-local.json、B/proof/external/monitor-verified.json、R/audit25/monitor/accept25-whole/、B/proof/multi/audit/monitor/accept25-multi/、B/audit/monitor/、B/proof/judgment/origin-flags.json |
| 工程 1 | 通过 | 格式、静态检查、类型检查、全部测试、依赖方向和许可检查通过，macOS 与 Linux 的 CI 通过<br>`engineering/ci/run-attempt4.json` | GitHub 53173401032 两平台八项成功，Linux 发布第 4 次才成功，前序无效可见帧未删除。Rust 690 通过，两项单独通过。两端 UI 353 同名、桌面脚本 12。首轮开发服务器测试超时，降低并发后原超时值全绿。工程命令和编号实测分别裁定。<br>见 full25/green/{final-base,engineering-b,engineering-c}、B/proof/external/ci-check.json、B/proof/external/names/{summary.json,all.json,tagged.tsv} |
| 工程 2 | 通过 | 界面和代码里不再有审批档位、沙箱、助手、iWork 记忆和自动审查（旧数据解码除外）<br>`independent/source/source-verdict.json` | 逐文件分类 260 个生产与构建对象，核 148 条协议路由与 36 条专项检查、双方包内共同的 1093 个运行时文件。兼容协议、旧数据和测试字面量已区分。未检出仍可使用的权限档位、沙箱、助手、自设记忆或自动审查。<br>见 B/proof/static/D/proof/{source-verdict.json,production-audit.tsv,proto-routes.tsv,route-checks.tsv,legacy-disposition.tsv,web-actions.json}、B/proof/static/coverage/supplement.json |
| 工程 3 | 通过 | 打包后的应用能全新安装，也能从旧版升级<br>`independent/linux-checked.json` | Mac 同摘要解压包在隔离空白目录和旧库副本可启动，Ubuntu arm64 安装包另有实装、升级、重开和原生交互记录。两份旧库回退均实际读取。<br>见 origins/{pinned.json,double-zip.json,host-build.json}、B/proof/external/{linux-checked.json,rollback-confirmed.json}、blank 1–13、1–2 |

## 用户增补

| 编号 | 判定 | 验收项与复核位置 | 观察与边界 |
| --- | --- | --- | --- |
| 输入框选择 | 通过 | 输入框直接选择厂商和模型<br>`inspect/blank25-44.png` | 默认厂商未登录时，明确选 Codex 及可用模型，或点击快捷入口后发送。草稿、附言、附件切页保留，设置未被改写。任务内同厂商换型作用于下回合。远端 Claude 的切换另验。<br>见 3–14、blank 24–210、blank 461–465、twin25 9–62、B/proof/external/menu25-evidence.json |
| CLI 模型列表 | 通过 | 两家模型列表由 CLI 自动获取，不得写死<br>`independent/source/cli-source.json` | 两家原生、原适配器和可选值大小写及顺序相同。260 个 Git 对象核对了目录来源和现有型号别名，未见枚举写死。21 项在五分钟内，远端 139 超时限只作选择证据。真实 CLI 两次未改变目录，增删和失效仅有受控测试。<br>见 307–336、R/evidence/catalog25/、B/proof/external/{menu25-evidence,cli-source}.json、B/proof/external/cli-source-pages.tsv、B/proof/judgment/supplementary.json |

## 编号需求

| 编号 | 判定 | 验收项与复核位置 | 观察与边界 |
| --- | --- | --- | --- |
| O-1 | 通过 | 想法入口空项目与唯一区域<br>`R144` `U308` `U336` | 初装直接进入总入口。无可用项目时提示添加。已有可用项目后，文字和附件可直接发送，未要求选项目或新建对话。<br>见 1–2、blank 1–13、blank 29–68、blank 170–210 |
| O-2 | 通过 | 明确归属及改归属<br>`R152` | 新建、向已有任务追加和派生子任务均有回执。改归属后在新项目另建，原任务收到重定向，原内部对话没有拼入新任务。<br>见 357–365、482–485、1355–1470 |
| O-3 | 通过 | 逐字原话和背景<br>`R152` | 直接对照提交原文与详情，标点、换行和附件保留，补充背景单列。<br>见 357–365、484–485、1409 |
| O-4 | 通过 | 多项目候选<br>`R148` `R150` | 两个同等相关的项目同时出现，切页后尚未派发，明确选定才进入该项目。<br>见 1358–1386 |
| O-5 | 通过 | 总入口并行接收<br>`R144` `R287` `U336` | 入口忙时可接续输入，排队可见。代码出现在所派任务工作区。<br>见 357–365、482–483、1173–1193、1314 |
| O-6 | 通过 | 其他项目仅索引<br>`R151` `R152` | 核对跨项目索引上限和项目内标记。所见索引没有带出内部对话，改属后的条目也另查过。<br>见 1111、1353、1409、lag.jsonl |
| O-7 | 通过 | 入口查询取消重试<br>`R157` `R158` `R160` | 查询、取消和重试实效逐一复核。四项应取消，另项目重名和不应取消的三项保留。初判错用取消后页面作为取消前证据，补查 1164。<br>见 1164–1222、1317、1346–1354、1864–1873、1945–1965、query-queue.json |
| O-8 | 通过 | 跨应用快捷键<br>`U273` `U336` | 受托在 Ubuntu 隔离桌面从另一应用唤起本包，独立核对焦点和输入回显。锁屏的本机不作可见桌面证据。<br>见 B/proof/external/linux-checked.json、full25/linux/evidence-native25/file25/native.jsonl、B/proof/judgment/supplementary.json |
| I-1 | 通过 | 双栏正文与回复<br>`U330` `U338` | 并存任务下，左侧信件与右侧详情、选项和答复在同一页。<br>见 481、620–621、658–670 |
| I-2 | 通过 | 五类信全部操作<br>`R238` `U300` | 选择、确认、议题、验收和通知都在收件箱处理。包含否定、附言、退回、一次拆分十项和不同合入决定。<br>见 481、620–714、495–517、1096、retry25 139–160 |
| I-3 | 通过 | 中断续接<br>`R240` `R244` | 独立旧库各自验证放弃和继续。抢点继续只生效一份，另一端看到来信已处理提示。<br>见 269–292、555–563、twin25 1–27、twin25/right 1–13、B/proof/external/rollback-confirmed.json |
| I-4 | 通过 | 缺字段不送达<br>`R246` `R296` | 工具缺必填字段被退回，未生成不完整的用户信。空表单无法误作有效提交，可明确选择不回答。<br>见 232–250、1272–1292、task25A 84–101 |
| I-5 | 通过 | 原任务续跑与去重<br>`R245` `R300` `R894` | 同一任务收到双信答复后合成一次执行。双端相反答复仅胜方附言进入交付。三个附件的两份答复在中断后均用原编号收讫。<br>见 255–292、529–565、2070–2113、B/proof/multi/data/race-answer.jsonl、B/proof/external/rain-confirmed.json、B/proof/judgment/supplementary.json |
| I-6 | 通过 | 进度留在执行记录<br>`R238` `U338` | 检查十项交付的执行记录与同期收件箱，进度和工具流水没有单独发给用户。<br>见 620–621、1084、B/proof/checks/ten-clean/observed.json |
| I-7 | 通过 | 旧信优先与筛选<br>`R238` `U338` | 按类型筛选时待答复优先，处理通知不额外增加待答复数。<br>见 481、620–629 |
| I-8 | 通过 | 信件和节点互跳<br>&#96;inbox_task_inbox&#96;<br>&#96;branched_tree&#96;<br>test25 #5–46 · checks/navigation.json | 在空白宿主的已停机副本中，由已答、撤销和同标题信件共四次进入对应树，图中父子节点同屏，目标边框与标识吻合。原轮还核对了由节点返回原信和插话。<br>见 715–739、test25 5–46、B/proof/inspect/verified.json<br>另核同题不同答、父项验收和撤回信，四次均一键显示一父三子，目标描边与另外三张卡片可区分。 |
| I-9 | 通过 | 交付证据预览<br>`R265` `U320` | 直接核对差异、检查、验证办法、遗留和附图，可放大再收回。重启后图文和可选动作保持。<br>见 698–714、1086、retry25 154–157 |
| I-10 | 通过 | 连续键盘操作<br>`U299` `U338` | 以键盘连续切换信件、选择、填附言并答复，对照操作类型和结果。<br>见 631–654 |
| T-1 | 通过 | 树的缩放折叠搜索<br>`U325` `U339` | 横向展开、缩放、折叠和搜索定位均有操作及结果。性能门槛另计。<br>见 498–526、986–1003、2114–2183 |
| T-2 | 通过 | 节点实时栏位<br>`U327` `U339` | 标题、状态、厂商、子任务及待答数随进展变化，末项由待验收到完成时子项仍为十项，待答数从一变零。<br>见 495–517、1080–1103、B/proof/checks/ten-clean/observed.json |
| T-3 | 通过 | 人工与工具派生深度<br>`R257` | 人工和工具派生可查原因，核对第五层边界与越界拒绝。<br>见 1297–1309、1445–1470 |
| T-4 | 通过 | 上下文精简继承<br>`R257` | 逐一核对十个已结束子项的起始记录，带所需目标和背景，未照搬父任务原文或专属标记。<br>见 522、2114–2183、closed-children.json、B/proof/judgment/ten-return.json |
| T-5 | 通过 | 工作区独立<br>`R1025` | 十子一父的工作区和分支分别对应，事件 595 有四个独立活动回合。离散磁盘快照本身只抓到两棵树。另组实际四路和十六路验证进程、路径和提交。<br>见 Parcel25.jsonl、B/proof/checks/peak.json、R/evidence/load25/group04、R/evidence/load25/group16 |
| T-6 | 通过 | 十项议题拆分<br>`R258` | 一封信点一次创建十个子任务，逐项核对标题、数目和来源。<br>见 495–517、1084、B/proof/judgment/ten-return.json |
| T-7 | 通过 | 子任务交回<br>`R258` `R1023` | 十项结果一次回到父项，每项含结论、改动和遗留。父分支十个子提交，56 个单测与另行 1825 个输入通过。另核对合入前后 Git 差异。<br>见 1080–1103、1268、ten-console.log、B/proof/checks/second.json、B/proof/judgment/ten-return.json |
| T-8 | 通过 | 相同行冲突恢复<br>`R263` `R1025` | 两子任务并行改同一行。合并冲突期间出现临时标记，未推进父分支，恢复后重交。两种颜色最终并存。初判额外要求所有瞬时快照无冲突标记，未满足该额外假设。<br>见 1155–1159、1231–1244、Weave25.jsonl、B/proof/checks/settled/weave-transient.json |
| T-9 | 通过 | 目标分支合入<br>`R264` `R1019` | 正常合入、不同意合入、延迟确认、目标污染与前移、同信抢合入均核。中断后重新检查，用户确认前目标不变。未做真实外部推送。<br>见 1247–1258、1843–1845、1925–1938、blank 861–918、retry25 154–206 |
| T-10 | 通过 | 整树取消并保留改动<br>`R255` `R303` | 取消对话给出连带任务数。核对运行、等待的子任务和分支保存，取消中重启最终已取消。远端 Claude 另有进程和尾标验证。<br>见 1880–1894、2020–2045、B/proof/external/cancel-verified.json |
| T-11 | 通过 | 跨项目单独验收<br>`R255` | 跨项目子节点项目名正确，子项独立验收并合到自身目标，未向父分支写入另一项目文件。<br>见 1647–1654、1678–1693、Blink25.jsonl、Bridge25.jsonl |
| T-12 | 通过 | 用量合计<br>`U339` | 逐一对照十一项显示。十个叶节点自身与合计相同，根合计包含子项。按界面精度求和约 153.75 万，根显示 150 万，保留舍入差。<br>见 1268、B/proof/checks/ten-clean/observed.json |
| T-13 | 通过 | 任务详情和插话<br>`R186` `U343` | 逐页查看任务目标、状态、信件、改动、交付、工具记录，执行中连续插话和附件实际送达。<br>见 715–739、1750–1770、1925–1927 |
| R-1 | 通过 | 工具权限和原子批量<br>`R159` `R246` | 越权查看、替他项撤信和缺字段被拒，自身撤信有效。未发现工具可以代用户答复。初判按等号匹配，实际报告使用冒号。<br>见 1104–1113、1272–1292、B/proof/checks/second.json |
| R-2 | 通过 | 追加提示词边界<br>`R23` `R159` | 原追加词仅说明协作工具，500 字可用，501 字被拦。自定义标记实际到达，可恢复。只核公开的附加内容，厂商隐藏提示词未取出。<br>见 339–356、blank 390–450、B/proof/rounds/upgrade25-001.json |
| R-3 | 通过 | 默认与边界并发<br>`R247` `R249` `U337` | 默认四个，零与超限无法保存，十六可用。并行时多余项排队，实际 CLI 父子进程另核。首次断言写死日期并且取样晚，原样保留。<br>见 343、403–405、blank 390–407、R/evidence/load25/group04、R/evidence/load25/group16 |
| R-4 | 通过 | 待答复释放执行名额<br>`R249` `R300` `R339` | 上限一时，发信后其他任务取得名额。回复优先于两项新工作，实际占用峰值一。把已结束回合等待校验与实际执行区分。<br>见 167–258、blank 1000–1201、reconciliation/blank25/ |
| R-5 | 通过 | 完全权限<br>`R31` `R35` | 两家执行都见完全权限与确认。一次拒答后的同连接系统补充提示不重新开会话，另附事件核对。无权限档位和审批 UI。<br>见 18、88、sessions.json、B/proof/rounds/、B/proof/external/echo-verified.json、B/proof/judgment/modes-{short,remote}.json |
| R-6 | 不通过 | 厂商能力保留<br>`R50` `U299` | 两家原生提问能转信。Claude 后台和子代理自然回报，计划模式可用。Codex 用户目录同工作树的终端专属工具、插件不齐，不能认定所有工具保留。定时只核对公开能力和等待行为，未创建持久自动化。<br>见 71–164、1598–1666、blank 919–999、B/proof/vendor/paired-verified.json、B/proof/external/echo-verified.json、B/proof/external/echo-chains.json |
| R-7 | 通过 | 默认模型和报告<br>`R35` `R147` `R319` | 两家都核对跟随厂商时无 Model 参数、明确选型追加 Model。界面实际型号与回执相符。项目跟随全局从 Claude 切至 Codex 时未带入对方型号与强度，切回保留原值。<br>见 745、749–750、978、B/proof/rounds/、B/proof/external/menu25-evidence.json、B/proof/external/joint25c-received.json |
| V-1 | 通过 | 版本、身份与禁选<br>`R30` `U309` | 本机未登录的 Claude 禁选，有原因及重新检测入口。远端 Claude 另有同版实测。原厂可执行映像、版本、模型列表、重新检测前后分别核对，未读登录文件。<br>见 16–19、307–336、blank 207、blank 384–417、B/proof/external/menu25-evidence.json |
| V-2 | 通过 | 双厂商 ACP 实跑<br>`R36` `R322` | 两家原版适配器均经共用客户端建会话、流式执行、取消和续接，并显示用量。取消有请求与进程退出证据，未把协议发出当服务端回执。可见时延另判。<br>见 B/proof/static/D/proof/、B/proof/external/{menu25-evidence,echo-verified,cancel-verified}.json、B/proof/rounds/、twin25 25–62 |
| V-3 | 不通过 | 终端环境对照<br>&#96;terminal_comparison&#96;<br>&#96;terminal_comparison&#96;<br>independent/paired-verified.json · independent/echo-verified.json | 同目录两轮 Codex TUI 138 项、应用 134 项，应用缺 12 个终端工具和 visualize，另有三项非 iWork 差异。Claude 直接 -p 38 项与应用 47 项也有差异，交互版停在信任项目页。原厂裸 ACP 均更接近应用，但不能替代终端。记忆位置与全部有效设置无可核实证据。<br>见 814、1129、1463–1540、1732–1739、four-way.json、B/proof/vendor/paired-verified.json、B/proof/external/echo-verified.json、B/proof/judgment/supplementary.json |
| V-4 | 通过 | 绑定厂商改模型<br>`R301` `U313` | 迁入任务启动前可切 Codex，启动后锁定。换模型在同一任务后续回合生效，远端 Claude 独立复验。<br>见 741–754、978、twin25 13–62、B/proof/external/menu25-evidence.json |
| A-1 | 通过 | 完整项目操作<br>`R145` `U334` | 添加、初始化、新建、克隆、定位、置顶、移除与重加均核，移除不更改仓库，历史重新显示，原生拖入由受托 Linux 桌面补证。<br>见 blank 1–13、blank 211–235、blank 273–287、blank 345–383、B/proof/external/linux-checked.json |
| A-2 | 通过 | 三处附件传递<br>`R286` `U273` | 总入口、插话和回复分别加图及文件。逐字节核对内容，两张盲测图、票号和计算结果匹配，20 MiB 及多一字节分别验过。<br>见 blank 29–68、blank 411–415、715–739、931、B/proof/external/{rain-confirmed,linux-checked}.json |
| A-3 | 通过 | 配额模型降级<br>`R21` `R298` `U291` | Claude 三项额度与原生窗口相符。Codex 七天窗口重新检测后从 48% 变 47%，检测前仍为旧值。未登录一方展示破折号。<br>见 18、blank 207、blank 384–417、load25 6、B/proof/external/{quota-*,menu25-evidence}.json |
| A-4 | 通过 | 历史检索导出删除<br>`R879` `U343` | 按工具执行编号定位已完成任务。已合入和未合入各删除一条，删除前后 Git、工作区和对应合成会话文件元数据相同。Linux 系统面板导出另验。<br>见 956、986–1003、alive25 32–78、B/proof/multi/data/history-*.json、B/proof/external/linux-checked.json、B/proof/judgment/supplementary.json |
| A-5 | 通过 | 手动创建<br>&#96;create_with_and_without_worktree&#96;<br>upgrade25 #36–45、#368–376 | 手动选项目、厂商、型号、是否写代码和标题目标。两家分别实跑，校验填写边界与默认选项。<br>见 blank 237–272、blank 301–312、twin25 63–71、B/proof/external/menu25-evidence.json、manual.jsonl |
| A-6 | 通过 | 提醒与应用角标<br>&#96;notification_and_badge&#96;<br>linux/native/notice25/notice-check.jsonl | 受托 Ubuntu 虚拟机安装的隔离桌面上，应用角标随待答数从四递减到零。D-Bus 和通知程序只收到一次系统提醒。Mac 锁屏无独立实证。<br>见 622–629、B/proof/external/linux-checked.json、full25/linux/evidence-native25/notice25、B/proof/judgment/supplementary.json |

## 产品意图

| 编号 | 判定 | 验收项与复核位置 | 观察与边界 |
| --- | --- | --- | --- |
| 意图 1 | 通过 | 借鉴原文的模式重做 iWork，总入口接住想法，收件箱负责拍板，任务树看全局。<br>`ui/upgrade25.jsonl.gz` | 可从总入口启动，在收件箱答复、派生、验收，再从任务树追踪子项和交付。另从已答、撤回的信定位父子节点。<br>见 blank 29–68、481、620–714、1080–1103、test25 5–46、B/proof/judgment/ten-venues.tsv |
| 意图 2 | 通过 | 符合新模式的基建继续用，不符合的重构。<br>`independent/source/route-checks.json` | 原有账户身份校验、协议字段、事件和订阅仍在。任务、信件、分支和工作区可跨重启衔接，旧数据有独立解码和迁入证据。<br>见 B/proof/static/D/proof/{source-verdict.json,proto-compat.tsv}、B/proof/static/coverage/retained-links.tsv、reconciliation/upgrade25/report.json |
| 意图 3 | 通过 | 去掉手动和自动模式，一律完全权限，不考虑沙箱。<br>`independent/source/source-verdict.json` | 按连接、回合和命令核对完全权限。299 条 Prompt，298 个完全权限设置及确认，1 次同连接明确拒答后的补发。连接 4 收到用户明确空答后，同一已确认完全权限的连接补发一次提示，因此 299 条提示对应 298 次独立设置。已核对补发前的权限和空答记录。另测的 16 路补充组 19 回合均确认完全权限。<br>见 B/proof/judgment/mode-closure.json、B/proof/judgment/modes-{short,long,wake,remote}.json、B/proof/rounds/load25-001.json |
| 意图 4 | 不通过 | 不侵入 Claude 和 Codex 的自身行为，保持原汁原味，去掉 iWork 自己的记忆等旧设计。<br>`independent/paired-verified.json` | 旧的自有记忆已清退。真实终端与应用仍见工具差异，不能证明原厂体验一致。Claude 后台和子代理自动回报已核实。设置与记忆位置另见厂商 1。<br>见 B/proof/external/echo-verified.json、B/proof/vendor/paired-verified.json、B/proof/static/D/proof/legacy-disposition.tsv |
| 意图 5 | 通过 | 只接入 Claude 和 Codex，都通过 ACP，可以追加一小段提示词。<br>`checks/index.json` | 仅见 Claude Code 和 Codex 两个运行时走 ACP。可追加说明和挂载协作工具。菜单获取时调用原厂 CLI，实际任务另核原厂程序与适配器进程。<br>见 B/proof/static/D/proof/{production-audit.tsv,vendor-io.json}、B/proof/static/coverage/supplement.json、B/proof/judgment/modes-{short,remote}.json |
| 意图 6 | 通过 | 不要自动代码审查，不要助手角色，任务直接选厂商。<br>`independent/source/legacy-disposition.tsv` | 手建任务可选厂商，子项可跟随或指定。验收与退回均经界面进行。自动检查执行项目命令，未发现自动代码审查、助手或团队角色。<br>见 blank 237–272、blank 301–312、twin25 63–71、B/proof/external/menu25-evidence.json、B/proof/static/D/proof/{proto-routes.tsv,web-actions.json,legacy-disposition.tsv} |
| 意图 7 | 不通过 | 不分版本，一次全部做完。<br>`checks/package-ledger.tsv` | 本轮按单一提交验收。终端能力不一致且若干保留项未获证，未达到一次交付全部要求的条件。未拿其他提交的结果抵扣。<br>见 origins/{pinned.json,interface-pinned.json,double-zip.json}、B/proof/external/linux-checked.json、all-88.tsv |
| 意图 8 | 缺证 | 全程由 Agent 自主开发、决策和验证，没有用户指导或参与，并遵循基本软件工程原则，验收也由 Agent 完成，通过后自动合入 `main`。<br>`history/commit-index.tsv` | 实现与验收分离。验收方自行设计、操作和复算，未改产品。独立分支可见 139 个提交、76 份决定，抽核时 main 仍为 c25ae20。5 个提交信息未匹配编号，不能证明全部开发动作及中间提交均符合约定。全部通过后自动合入的条件尚未成立。 五份后补说明与 13 处候选测试关联均已复核，不能追认各原提交当时的结果。<br>见 B/proof/static/coverage/{history.json,commit-index.tsv,design-index.tsv}、R/preparation/requirements.tsv、B/proof/judgment/history-extra.json<br>5 条遗漏已在 <code>history/references.json</code> 逐条补关联。单列 Git 注释，原始提交信息与判定均保留。 |

## 旧基线保留的条款

| 编号 | 判定 | 验收项与复核位置 | 观察与边界 |
| --- | --- | --- | --- |
| FR12 | 通过 | 流式输出、取消和关窗继续<br>`ui/alive25-first.jsonl.gz` | 核对流式消息、工具状态和取消。关窗后保持执行，整个客户端退出时后台持续工作，重开可见交付。取消后的工作区保留，厂商程序退出另有进程链。<br>见 alive25 first 21–22、alive25 1–78、1880–1894、2020–2045、B/proof/external/cancel-verified.json、B/proof/multi/data/alive25-operations.tsv |
| FR15 | 通过 | 用量和账户状态<br>`independent/quota-blank25-207.json` | Claude 短窗和两个长窗，与 Codex 七天窗口分别核对原厂快照。切页时沿用上次结果，重新检测后刷新。自身和子树用量按页面精度比对。未触发登录或更改私人配置。<br>见 18、blank 207、blank 384–417、load25 6、B/proof/external/{quota-*,menu25-evidence}.json、1268、B/proof/static/coverage/retained-links.tsv |
| FR18 | 通过 | 本地记录保留<br>`ui/alive25.jsonl.gz` | 任务与记录留在本机，可手动清理和导出。核实两项已合入与未合入的删除前后快照，仓库、工作区和合成会话文件元数据保留。旧私聊只读，未将旧版自动清理设置计入。<br>见 956、986–1003、alive25 32–78、B/proof/multi/data/history-*.json、B/proof/external/linux-checked.json、B/proof/external/rollback-confirmed.json |
| FR19 | 通过 | 项目管理<br>`ui/blank25.jsonl.gz` | 打开本地、拖入、初始化、新建、本地 Git 地址克隆、仓库去重、重新定位、置顶与恢复均验。默认项目根和逐次改位置可定位到实现。设置项以正文 386 行为准，不要求旧全局根目录开关、团队与草稿。<br>见 blank 1–13、blank 211–235、blank 273–287、blank 345–383、B/proof/external/linux-checked.json、B/proof/static/coverage/retained-links.tsv |
| AC10 | 通过 | 退出、重开、恢复<br>`ui/alive25.jsonl.gz` | 关闭窗口及退出客户端后同一后台完成任务。重开状态完整。强制重启后通过事件、命令和仓库核对，没有观察到重复提交或答复。<br>见 alive25 first 21–22、alive25 1–78、B/proof/multi/data/alive-reopened.json、reconciliation/upgrade25/interruptions.json、B/proof/multi/data/race-mergeboth.jsonl |
| AC19 | 不通过 | 真实并发与事件保留<br>`ui/load25.jsonl.gz` | 真实满额、排队及重视图命令均有重叠。真实运行中已达到 4 路和 16 路，另有一项排队，均无崩溃或事件遗漏。分项列出客户端、后台、适配器及厂商进程。首轮受锁屏限制。后续[实屏补验](evidence/screen25.md)在原版同窗同段复核，4 路十万条历史切换 P95 为 84 毫秒，期间帧间隔 P95 为 22、P99 为 41 毫秒，超过 16.7 和 33 毫秒上限。16 路一般帧时通过，500 节点缩放 P95 为 19 毫秒，仍超过专项门槛。<br>见 `target/visible25/` 中 `screen25/visible-metrics.tsv`、`screen25b/visible-metrics.tsv` 和两组 `closure-02.json`。<br>见 B/proof/judgment/{pressure-evidence,performance-inputs}.json、B/proof/judgment/performance.tsv、B/proof/judgment/answer-primary.tsv、reconciliation/load25/report.json、B/proof/judgment/virtual25.json、B/proof/judgment/answer-extended.tsv、B/proof/clock/ |
| AC33 | 缺证 | 附件传递<br>`independent/rain-confirmed.json` | 真实拖放、粘贴和选择图文后，收件方能读图、读文件并正确计算。20 MiB 落盘，多一字节拒绝且说明原因。两家实际暴露的图像能力无可用的原生负例，无法让不支持图片的真实会话触发提醒，不能以模拟响应代替。<br>见 blank 29–68、blank 411–415、715–739、931、B/proof/external/{rain-confirmed,linux-checked}.json、B/proof/static/coverage/retained-links.tsv、B/proof/external/rain-confirmed.json |
| AC34 | 通过 | 项目识别与恢复<br>`independent/linux-checked.json` | 专用文件夹、无网络本地 Git 地址和未初始化文件夹均能添加。完成一次初始化提交，移除后仓库摘要未改变，重加显示历史。<br>见 blank 1–13、blank 211–235、blank 273–287、blank 345–383、B/proof/external/linux-checked.json、blank/Pier25.jsonl |
| 第7章 | 通过 | 进程、协议、分层与技术栈<br>`independent/source/route-checks.json` | 常驻后台、Tauri、分层和原厂 ACP SDK 有源码及实包核对。IPC 限同用户，有证书比对叶签名，无证书比对安装目录和映像清单。核对 Protobuf、长度帧、二进制通道、16 ms 补丁、虚拟列表和增量渲染。最重视图是否流畅另按第 14 章核定。<br>见 B/proof/static/coverage/retained-links.tsv、B/proof/static/D/proof/{proto-routes.tsv,route-checks.tsv,proto-compat.tsv}、B/proof/multi/data/alive25-operations.tsv、B/proof/external/names/all.json |
| 第8.3节 | 通过 | 账户合规<br>`independent/source/vendor-io.json` | 核对两家原版入口、进程映像和包内容。原厂既有登录由本机 CLI 使用，产品无自有登录、代付、转售或凭据中转入口。未读取用户登录材料，也未要求登录。仅判产品的可核实现约束。<br>见 B/proof/static/D/proof/{vendor-io.json,io-audit.tsv}、B/proof/static/coverage/supplement.json、B/proof/external/{echo-verified.json,cancel-verified.json}、B/proof/vendor/paired-verified.json |
| 第12章 | 通过 | 持久化与投递<br>`independent/retry25-rounds.json` | 回放与投影相符。核实双端答复和合入互斥、取消两阶段、退出恢复。未交到厂商的附件答复经历后端不可用，重试后两份均由原编号标记已消费。只据观测判断，不声称所有情况端到端恰好一次。<br>见 reconciliation/upgrade25/{report.json,interruptions.json}、B/proof/multi/data/{race-answer,race-mergeboth}.jsonl、B/proof/external/rain-confirmed.json |
| 第14章 | 不通过 | 性能目标<br>`virtual/virtual25.json` | 取第一和第二个独立八小时段，未拼接其他版本。含业务的八小时物理占用按首尾分别增长 35.36% 和 32.84%，中位数分别增长 61.11% 和 30.94%。初末页面相同，新增项目后布局有变化。开发后同一布局稳定窗的首尾变化分别为 −11.83% 和 −3.59%。两组 RSS 均下降，数据不足以判断存在泄漏。补验还确认日常帧时、流式显示及保留后台重开超限，实际按键 P95 和切换耗时 P95 达标。见[实屏与重开](evidence/screen25.md)和 `target/visible25/screen25-start/times.tsv`。<br>见 B/proof/judgment/performance.tsv、B/proof/judgment/performance-inputs.json、B/proof/judgment/answer-primary.tsv、B/proof/wake-run/capacity-{04,16}.json、B/proof/judgment/observed-eight-hours.json、B/proof/idle/adapters.json、B/proof/judgment/virtual25.json、B/proof/judgment/answer-extended.tsv、B/proof/clock/<br>运行 <code>python3 -IB answers.py</code> 复算答复恢复。运行 <code>python3 -IB duration.py</code> 复算长测窗口。两个命令均从 <code>evidence/round13/</code> 执行。 |

## 范围核对

| 编号 | 判定 | 验收项与复核位置 | 观察与边界 |
| --- | --- | --- | --- |
| 旧基线 | 不通过 | 旧基线保留范围<br>`independent/source/retained-source.tsv` | 只采用正文明确保留且不冲突的 12 项。长时增长和缩放没有达到保留门槛。真实并发下的[实屏测量](evidence/screen25.md)有超限项。不支持图片的真实模型对应提示仍缺证。<br>见 all-88.tsv、B/proof/judgment/retained-fixed.tsv、B/proof/judgment/performance.tsv |
| 非目标 | 通过 | 非目标<br>`independent/source/legacy-disposition.tsv` | 核查可达入口、设置、协议分发和包，未发现额外厂商、团队、流程编辑器、任务互问、自设记忆与技能管理、预览、审批沙箱、手机远程、多人、插件市场、预算控制、PR、Issue 或 Windows 发布。原厂自带工具与 iWork 的产品入口分判。<br>见 B/proof/static/D/proof/{production-audit.tsv,route-checks.tsv,proto-routes.tsv,web-actions.json}、B/proof/static/coverage/supplement.json |
