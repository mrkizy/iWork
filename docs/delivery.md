# iWork ADE 试用与交付说明

**候选版仍在验收。** 源码在 `ade-task-first`，这个分支已用于运行 GitHub Actions。`main` 和回退标签 `before-ade-20261231` 保持在 `c25ae20`。请先核对[当前验收结果](acceptance.md)。[历史记录](acceptance-11.md)里的旧包不能用于本轮验收。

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

## 发布限制

Codex 的原厂 ACP 与交互终端存在[工具、插件和技能差异](decisions/0020-vendor-parity.md)。[逐版探测](decisions/0063-codex-previews.md)还没有找到满足全部条件的组合。高刷新率 Mac 使用[单窗口 WebKit 适配](decisions/0060-display-rate.md)，系统升级后可能失效。性能、双厂商任务、升级、连续运行等本轮判定以[验收记录](acceptance.md)为准。

## 升级和回退

停掉客户端和后台，备份旧应用、整个数据目录、任务工作区与项目，再整包替换。迁移前程序会另存 `backups/before-ade-*.db`。回退时停机，保留升级后新增的数据和未合入的代码，再整体还原旧包与原数据。只有自动快照时先按[恢复步骤](../README.md#备份和回退)在副本上复核。仓库、远程和厂商自身的变化需另行核对。
