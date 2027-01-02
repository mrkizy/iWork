# 第十三轮的实包与复核方法

下文保留第十三轮补验前的证据和局限。[后续实屏与启动核对](screen25.md)补入了同一提交可见时的实测值。最新[逐项结果](../acceptance.md)将 AC19 从缺证改为不通过。这里说明如何定位原件、哪些数可以直接比较，以及哪些结论仍缺证据。下列路径以交付目录 `target/delivery25/evidence/round13/` 为起点。

## 核对是不是同一份程序

直接打开交付目录里的 `iWork-ADE-4d6de3c7.html` 可查阅记录，`acceptance.tsv` 可用表格软件打开。命令行核验需要 Python 3.11 或更高版本，不需要安装第三方库。离线还原源码与核对提交另需 Git。`iwork-ade.bundle` 保留送测提交，`reports.bundle` 单独收录验收后编写的四份说明，按交付目录里的 `README.md` 可顺序还原。

- 唯一需求原件和[仓库副本](../requirements/iwork-ade.md)的 SHA-256 均为 `304eb2acffc34e65409749194e943df543bad1544af63b5145dab06401bce0d7`。另核输入框直选厂商和模型，以及两家模型目录的来源。
- 产品提交 `4d6de3c7cbbe14a73ee6e7c9fd7c8c2edc6954a4`，树 `6ab86d0cdfd7710b20848f94b7966764400aa2cd`。安装包、应用内的可执行文件及原始适配器摘要见 `../checks/fixed.json` 和 `checks/package-ledger.tsv`。用交付目录中的 Git 离线包可以还原送测代码。提交之后生成的结果文档另列。
- 工程检查使用 [GitHub Actions 运行 53173401032](https://github.com/mrkizy/iWork/actions/runs/53173401032)。前三次 Ubuntu 发布检查因基准初始样本无效失败，第四次 8 项通过。见 `engineering/ci/`。本机前端全量首次有一条超时，保留 `engineering/engineering-b/ui.log`，定向和限两个工作线程重跑 353 项全通过，见 `engineering/engineering-c/`。另见 `engineering/rust/` 中的 690 项及两条单独启动的计时测试。
- 界面证据每组从 1 起编号。`ui/组名.json` 记录程序摘要、操作数、异常、截图位置和整组校验值。同行的 `.jsonl.gz` 还原请求和回执，包含每步原件摘要。运行时标识和本机路径按类别脱敏，附件正文保留长度和摘要。界面组名和步骤号可在离线页检索。检查时不能用另一次成功替代原始失败。
- 原表中的 `R`、`B` 是独立验收临时目录的代号。`results/requirements.tsv` 和 `results/all-88.tsv` 保留预定检查与结论。`results/routes.json` 把每条映射到归档文件。运行 `python3 -IB verify.py --tests '数据 5'` 或 `python3 -IB verify.py --tests V-3` 可查表。当多个条款指向同一个问题时，逐条计数。
- 独立方的报告和性能明细分别见 `outcomes/round13.md` 和 `outcomes/performance.tsv`。`outcomes/adjudication-index.tsv` 记录原件的路径、长度和摘要。`outcomes/index.json` 逐一对应到归档副本，同时记录脱敏前后的长度和摘要。运行 `python3 -IB outcomes.py` 核对原件清单、条款分布、旧数据逐行比对和回放记录。

## 两项用户增补

在输入框下方选厂商、模型和可用的思考强度。新任务直接使用选择，已开始的任务不能跨厂商，换同厂商型号从下一回合生效。[如何实际操作](../../README.md#在输入框选厂商和模型)。

| 运行地点 | 原厂取值途径 | 原版 ACP | 两次读取各自的可见项 |
| --- | --- | --- | --- |
| 本机 Codex 0.180.0 | app-server 的 `model/list` 分页 | codex-acp 2.18.0 | 9 |
| 远端 Mac Claude Code 2.1.358 | CLI 会话的 `supportedModels` | claude-agent-acp 0.120.1 | 15 |

顺序与值见 `sources.json`、`independent/compare-codex.json` 和 `independent/menu25-evidence.json`。两家共 21 次有效控件对照。`independent/source/cli-source.json` 记录 260 份源文件扫描、从取值到控件的调用链和失效时间。原厂两次查询之间型号没有增删，动态目录的来源能核对，真实变更场景没有发生。

## 用同一台机器核对一次操作

- 在 `upgrade25` 的第 498 步查看一次选齐 10 项。`inbox/cases.tsv` 可定位 14 种收件箱操作。`confirm/ten-return.json` 核对 10 项和另一次选取 2 项的父任务结果。同一批 13 个根任务在整段操作内共存，见 `modes/continuous.json`。
- `vendor/dual25/`、`independent/joint25a-received.json`、`independent/dual25-rounds.json` 和 `independent/joint25c-received.json` 对照跨厂商的根任务、子任务与回收。跨机匹配依据相同的事件和交付，不能用两台机器的墙钟相减估算延迟。
- `confirm/pressure-work.tsv` 区分 22 项开发工作与一项 6000 行差异。独立检查 8,580 次，并记录 142 项交付自测。提交、检验、界面验收和目标更新见 `work/`。长测用同一提交的 `load25`，旧版本的时长不累加。
- `answers.py` 对照答复的捕获、持久化、分派、ACP 写出和消费结果。首轮四路和十六路各 5 次，覆盖普通信与原生表单的直达和排队，以及普通信的冷续接。后两轮在两个并发档各复核直达和冷续接各 1 次。三轮共 18 次，另加十六路 2 次。补测单列，原始样本全部保留。
- `clockcheck.py` 核对 `clock/` 中的时间原件。三轮 12 次直达或排队均在限时内。6 次冷续接均需另查厂商耗时，只有带计时的组才能逐一核对进程出生标记、请求、响应和时间顺序。合并重叠区间，保留无法归属的耗时。四路 `wake25d` 和十六路补测 `wake25df` 的原始上界分别为 6,836 和 5,528 毫秒。从收到任意首字节起即停止扣减，上界分别为 1,659.544 和 1,731.451 毫秒。区分无关通知后，两次上界为 635.289 和 701.008 毫秒，均未另扣冲突检查。两组上界只适用于各自这一次。`wake25d` 十六路存在超时采样，仍缺证。补测全程也有超时，预定答复窗口内 304 个样本均符合精度。各次对照见 `clock/original/independent-verdict.md`。
- `duration.py` 按两个预定起点分别复算整段。首组含开发，第二组从工作完成后的稳定期开始。各自取开头的 120 秒和满 8 小时后的 120 秒。主进程及其专属 WebKit 合计为客户端。原始字节、缺测、进程标识变化、事件序号与连通状态一并保留。
- 两个 8 小时区间重叠，合用 7,416 点。各自覆盖 480 分钟、32 个 15 分钟区间，最大采样间隔 4.233 秒，最大心跳间隔 15.239 秒。厂商和其他短命进程分别有 197 和 14 次未能测量，未计成零。全部 102,360 个事件回放一致，包含 1,430 个新增事件。对照 `outcomes/prefix-before.json` 和 `outcomes/prefix-after.json`，原有事件、十万条历史和 500 个任务的记录均保持一致。
- 含开发窗口的物理占用超过 10% 增长上限。客户端和后台按首末采样分别为 +35.36%、+32.84%，两端窗口的中位数分别为 +61.11%、+30.94%，均值分别为 +58.25%、+31.38%。稳定窗的首末变化分别为 −11.83%、−3.59%，中位数分别为 −3.78%、0.00%。两种窗口中常驻内存均下降。稳定窗和常驻指标各自记录，未抵消超限。仅凭这些数无法确定是否有内存泄漏。
- 远端两份文件监测均记下一次 `CLAUDE.md` 从无到 134 字节的变化。独立验收方通过合成项目原文重建提交树与文件对象，核对四份快照和停机后文件。新工作区首次检出比打开会话早约 507 毫秒，字节与原提交完全一致。对应依据见 `outcomes/monitor-verified.json`、`outcomes/monitored-checkout.py.txt`，本机另见 `outcomes/monitors-local.json`。
- `supplements/` 包含三组答复补测的 237 个文件、本机附加观察和远端两份监测。观察程序正文内的主目录已脱敏，索引同时保留原始文件与归档文件摘要。`python3 -IB supplements.py` 在压缩包内逐个核对原件和测试报告，交叉验证首次检出的时间、文件指纹及会话打开顺序。
- `virtual.py` 使用原始帧按最近秩重算 P50、P95、P99 和最大值。Ubuntu 虚拟屏上 500 个节点缩放的 300 帧中 180 帧超过 16.7 毫秒，P95 为 28 毫秒。静止时 P95 为 24 毫秒。另一台 CI 的缩放 P95 为 55 毫秒，只能复查摘要。两次都没有扣除空载，均无并发。锁屏操作不能证明用户看到内容的时刻。

## 还要解决什么

1. [原厂环境对照](../decisions/0020-vendor-parity.md)和[270 个版本排查](../decisions/0063-codex-previews.md)未发现能满足全部条件的原版组合。Codex 在同目录两轮交互终端各列出 138 项，应用 134 项。差异含 12 个终端专用工具、visualize 和 3 项额外内容。Claude 的直接非交互入口 38 项，应用 47 项，交互入口停在项目信任提示。计数随入口暴露的工具、技能和插件而异，不能仅看总数相减。原厂适配器和终端的差异不能通过修改适配器或改写用户配置消去。重测要保留同目录、同 CLI、同一轮目录及工具明细。
2. `AC33` 的图像正例有真实附件记录。两家适配器均公布图像支持，现场没有原厂明确拒绝图像的可选型号。故障注入对应[插入前拒绝](../decisions/0074-model-image-rejection.md)，真实不支持场景仍缺证。见 `confirm/handshake-*.json` 和 `confirm/model-image-after25.json`。
3. `history/commit-index.tsv` 中有 5 条历史提交没有匹配到需求编号。`history/references.json` 与 `history/annotations.bundle` 给出事后对应的决定和测试，不能补证当时逐次执行过全部工程要求。没有改写历史。
