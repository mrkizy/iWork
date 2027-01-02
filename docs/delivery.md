# iWork ADE 试用与交付说明

**尚未通过全部验收，未合入 `main`。** 实包来自 `ade-task-first` 的 `4d6de3c7`。含[实屏补验](evidence/screen25.md)共核对 88 项，77 项通过、9 项不通过、2 项缺证。[逐项结果](acceptance.md)和[复核方法](evidence/round13.md)列出原始记录。`main` 和回退标签 `before-ade-20261231` 保持在 `c25ae20`。

## 试用路径

在可信、已备份的项目上，从总入口的输入框直接选择 Claude Code 或 Codex 和模型。可选值由各自的 CLI 提供。给出想法后在收件箱回答、拆分、退回或验收，在任务树看依赖、变更和检查记录。执行后厂商锁定，同厂商换模用于下一回合。代码任务用独立的 Git 工作区，合入目标分支前需要你确认。

**完全权限会带来风险。** 厂商可以联网，改动工作区以外的文件或推送。关闭窗口后后台仍工作，删除任务不会撤销已经执行的操作。

## 安装

先安装 Git，配置提交身份，按[首次打开](../README.md#安装和首次打开)安装并登录原厂 CLI。在交付目录 `target/delivery25/` 运行 `shasum -a 256 -c SHA256SUMS`。按 `evidence/checks/fixed.json` 核对提交和安装包。历史包的版本号可能相同。

| 文件 | 安装方式 |
| --- | --- |
| `latest/iWork-0.1.0-macos-arm64.zip` | Apple 芯片 Mac。解压后将整个 iWork.app 复制到应用程序。未作 Developer ID 签名和公证，系统可能阻止启动 |
| `latest/iwork_0.1.0_arm64.deb` | Ubuntu 24.04 arm64。在交付目录执行 `sudo apt install ./latest/iwork_0.1.0_arm64.deb`，再用普通用户从应用菜单打开 |
| `iwork-ade.bundle` | 用 `git clone -b ade-task-first iwork-ade.bundle iWork-ADE` 恢复分支和历史到新目录 |

## 验证情况和限制

- 两项增补通过。输入框直选厂商和模型，目录取自本机 Codex、远端 Mac 上的 Claude Code。各两次分别读到 9 项和 15 项。22 个开发任务和一份 6,000 行差异交付后，102,360 个事件回放一致。
- [原厂 ACP 与终端](decisions/0020-vendor-parity.md)的工具和插件仍有差异。含开发的八小时物理占用增长超过 10%，500 节点缩放在两次无并发虚拟屏上的 P95 分别为 28 和 55 毫秒，要求为 16.7 毫秒。高刷新率 Mac 使用[单窗口 WebKit 适配](decisions/0060-display-rate.md)，系统升级后可能失效。
- 原版实屏空载、4 路、16 路缩放 P95 依次为 17、19、19 毫秒。4 路切换帧时、流式显示与 4 次重开中的 3 次超限。部分冷续接、真实不支持图片的型号及历史开发过程仍缺证。原版历史报告与两份安装包保留在 `target/delivery25/`，最新证据见 `target/visible25/index.html`。
- `target/visible25/extra/candidate/` 下的同名试验包来自 `da04a754`，含长收件箱和键盘焦点修复。安装方式与上表相同。先在 `target/visible25/` 核对 `SHA256SUMS`。试验版未做新一轮完整独立验收和八小时复验，不能沿用原版通过项。

## 升级和回退

停掉客户端和后台，备份旧应用、整个数据目录、任务工作区与项目，再整包替换。迁移前程序会另存 `backups/before-ade-*.db`。回退时停机，保留升级后新增的数据和未合入的代码，再整体还原旧包与原数据。只有自动快照时先按[恢复步骤](../README.md#备份和回退)在副本上复核。仓库、远程和厂商自身的变化需另行核对。
