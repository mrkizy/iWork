# iWork ADE 开发约定

唯一产品依据是 [iWork ADE 重构需求文档](docs/requirements/iwork-ade.md)。产品意图优先。旧基线仅保留该文件点名且不冲突的部分。历史实现见标签 `before-ade-20261231`。实现者自己取舍、验证和记录决定，不等人工决策。影响行为、数据格式、接口或分层的决定先记录到 `docs/decisions/`。

- 使用中文写文档和汇报，提交信息用英文并标注需求编号。一次提交一个可验证的改动，行为测试、故障注入和属性测试随实现提交。
- Rust 2024，仓库固定工具链，Tokio，Tauri v2，SolidJS 和 TypeScript。依赖方向由 `scripts/deps-policy.toml` 约束。领域与端口无框架和 I/O。厂商差异只在适配层，版本控制走端口。
- 在独立分支开发，验收使用临时仓库、独立的 `IWORK_DATA_DIR` 和工作目录。不得在用户项目或正在使用的数据库试验。维护备份和回退路径。除用户决定的合入外不得改动目标分支。
- 两家运行时均使用原厂 CLI、原用户配置和完全权限。不得读取、记录或代管登录凭据。进程间使用校验身份的本机 IPC。只追加事件，投影、命令去重和投递同事务。客户端从订阅更新，逻辑不下放到界面。
- 协议字段和编号只增不改。用 `cargo run -p iwork-proto --example update-contract -- --additive` 登记新增字段。生成源码不入库。系统临时目录的重测试锁为 `lockf /tmp/iwork-heavy-test.lock`，不要重复加锁。全量检查见 CI 和使用说明。
- 按需求文档进行独立验收，逐项证据写入 `docs/acceptance.md`。真实运行时、安装包、时长和 CI 分别验证，未通过不合入 main。
