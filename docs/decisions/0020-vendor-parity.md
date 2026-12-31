# 0020 终端环境一致性的边界（V-2、V-3、R-2、R-6）

独立验收在 RiverLab 的同一个临时工作区分别使用交互式 Codex、codex exec、直接启动的 codex-acp 和安装包。两种 ACP 入口使用同一份原版适配器，CLI 是 Codex 0.180.0。工作区指示与自建技能都可见。直接启动的 ACP 和 iWork 只差应用自己的一个 MCP 服务及五个协作工具。但和终端比还存在下列差异。

- 只有交互终端有 codex_tui 服务及其 12 个工具，ACP 中还有终端清单没有的目标工具。非交互的 exec 与 ACP 的插件安装工具清单也有差别。
- 两个终端能看到 visualize 插件和同名技能，两个 ACP 入口都少这一项。原厂适配器的 [开发说明](https://github.com/agentclientprotocol/codex-acp/blob/main/readme-dev.md#L255) 解释了客户端渲染能力限制。固定版本的 dist/index.js 在 disableUnsupportedSkills 和 withoutUnsupportedSkills 中直接禁用并过滤它。见[版本核对](../evidence/codex-versions.tsv)。
- 四个会话都没有提供足以证明记忆位置的证据。应用不改写目录这一点不足以证明厂商确实加载同一处记忆。

对 npm 注册表中 25 个 2.x 正式版只取发行文件，禁用安装脚本。2.0.0 至 2.2.2 的六个包没有标准 systemPrompt 字段，2.3.0 至 2.18.0 的十九个包都有上述过滤规则。另查 2.18.1-preview.7 仍有该规则。对照 2.18.0 的 dist/index.js 和应用运行目录中的同名文件，逐字节一致。这个静态对照用于选型，不能代替每个版本的运行试验。

保留原版 2.18.0。降到不支持标准追加提示词的版本不满足 R-2，修改适配器不满足 V-2，代装插件、模拟终端服务或注入替代技能均超出产品意图。只有原厂版本能同时满足这些条件并且独立复测实际通过时，才能把 V-3 改为通过。
