# 0063 Codex 适配器的预览版本复查（R-2、R-6、V-2、V-3）

[0020 的对照](0020-vendor-parity.md)主要检查了正式版本。这次另外核对 npm 登记的 270 份 [codex-acp 发行归档](https://registry.npmjs.org/@agentclientprotocol%2fcodex-acp)，含预览版。逐包以注册表中的 SHA-512 核对包体，只对原始 JavaScript 做静态检查。逐包结果见[归档清单](../evidence/codex-previews.tsv)。静态命中用于选择实测对象，不代表对应功能已经通过。

| 范围 | 数量 | 代码特征 |
| --- | ---: | --- |
| 未同时找到标准追加提示词解析和模式校验 | 99 | 其中四份有字段名，无法仅凭字段确认它接入了会话 |
| 找到追加解析和模式校验，也找到禁用和过滤 | 165 | 包括 2.18.0 和 2.18.1-preview.7 |
| 找到追加解析和模式校验，未找到上述过滤 | 6 | 2.2.3-preview.20 至 .25。六份均未找到异步问卷处理与 ACP 内置 MCP 转接实现 |

在隔离目录安装原版 2.2.3-preview.25，以 `CODEX_PATH` 传入本机 Codex 0.180.0。使用新建的同一个空目录核对模型、模式和协作工具。结果如下。

- 该版确实接受完全权限，返回的 9 个模型与本机原厂分页接口按 ID、顺序相同。入口文件 SHA-256 为 `0f72e98ebd580b6097c7e12ab4668a577bb918cad43d14cbae2d1885644ef8ef`。
- 该版只公布 stdio 和 HTTP 两种 MCP 通道。现有适配层在握手阶段明确拒绝。另用独立协议试验，挂载一个临时的 stdio 测试服务，成功回读测试词。会话自报可见 visualize，未报交互终端服务。能力自报单列，不能替代功能验证。
- 在同一条件下两次要求原生异步提问，均收到正文后结束。没有表单请求，也没有交付答案的途径。2.18.0 对同题在第 7,801 毫秒发出一个异步单字段表单，前台先空闲，按原请求号答复后恢复。返回的答案和测试词均正确。只保留[事件类型、计数和时序](../evidence/codex-preview-probes.json)。
- [当前上游的技能处理](https://github.com/agentclientprotocol/codex-acp/blob/main/src/UnsupportedSkills.ts)仍直接指定 `visualize:visualize`。[异步提问](https://github.com/agentclientprotocol/codex-acp/blob/main/src/CodexAsyncQuestions.ts)需要适配器主动发出 ACP 表单。

继续使用 2.18.0。更换 MCP 传输也无法让缺失的原生问卷抵达应用。从文本推测问题有误答风险。无需更改任何用户设置或厂商文件。对原厂工具差异继续按 V-3 逐项比对，以上试验没有消除该差异。后续原版若同时具备这些能力，再固定新版本，完整复测。
