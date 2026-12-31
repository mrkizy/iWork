# ADR-0005 用依赖图检查分层

[设计说明](../design/ade.md)中的分层约束适用于正常依赖、构建依赖与部分测试依赖。单看直接导入容易漏掉传递依赖。依赖许可工具也无法针对每个 crate 约束架构。

每个工作区 crate 在 [deps-policy.toml](../../scripts/deps-policy.toml) 中有且只有一节。`scripts/check-deps.sh` 读取 Cargo 的实际依赖图，检查正常及构建依赖的工作区闭包、可选的直接依赖许可清单和传递禁用清单。领域、端口、核心连测试依赖也要满足不使用 I/O 框架的约束。组合入口可以依赖具体实现。

`scripts/check-deps.sh --selftest` 向依赖图的临时副本加入违规路径，要求合法依赖通过、每类违规都失败。该命令不修改清单。许可和依赖来源由 `cargo deny check` 另行检查。
