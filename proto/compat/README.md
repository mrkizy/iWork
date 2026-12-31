# 协议兼容契约与金样本

[ADE 要求](../../docs/requirements/iwork-ade.md)协议只增不减。兼容测试会检测改号、改类型、改名和删除。旧入口按[退役记录](../../docs/decisions/0029-protocol-retirement.md)标注，历史样本继续逐项解码。

```
proto/compat/
  README.md                       # 本文件
  v1/contract.binpb               # 主版本 1 的兼容契约：承诺不变的全部字段，只增不减
  v1/samples/<Message>.<n>.binpb  # 二进制金样本，用当时的类型编码；只增不改
  v1/samples/<Message>.<n>.txtpb  # 同一样本的 text format，人读，也作期望值
  v1/samples/<Message>.<n>.json   # 同一样本的 proto3 canonical JSON，TS 侧比对用
```

`<Message>` 是 `iwork.v1` 包内的短消息名（如 `Approval.1.binpb`），TS 侧按 `iwork.v1.<短名>` 查描述符。

## 协议主版本

契约目录 `v<N>`、proto 包名 `iwork.v<N>`、握手里的 `protocol_major`、数据库 `meta.protocol_major` 都是同一个数。真值是 proto 包名；Rust 侧 `iwork_proto::PROTOCOL_MAJOR` 由构建脚本从包名解析，不手抄。

## 两种操作，分开

契约与样本只增不改。标注废弃不改变既有字段的编码。

- **契约随新增单调扩充**（日常开发唯一允许的操作）：

  ```sh
  cargo run -p iwork-proto --example update-contract -- --additive
  ```

  它把当前描述符里契约还没有的消息、字段、枚举值追加进 `v<N>/contract.binpb`。契约里已有的任何条目，只要当前描述符与它不一致（编号、类型、label、名字、oneof 归属、枚举值），或者当前已经没有这个条目，工具就拒绝写入，逐条列出差异，退出码 1。

- **破坏性变更 = 升主版本**：包名改成 `iwork.v2`，新建 `proto/compat/v2/`，旧的 `v1/` 目录原样保留（旧程序的契约仍可查）。没有「在 v1 里重置」这个操作，`update-contract` 不提供 `--reset`；`v<N>/` 目录已存在而契约文件不见了，工具也拒绝从空重建。本次重构不升级主版本。

同一主版本下，写错的字段保持原编号并标记 `deprecated = true`，改用新的字段。后台收到已退役的命令或查询时返回 `UNAVAILABLE`。

## CI 检查（`crates/iwork-proto/tests/compat.rs`）

1. **契约比对，双向**：
   - 契约 → 当前：契约里每个字段「同名、同编号、同类型、同 label、同 oneof 归属」，每个枚举值「同名、同值」；契约里有、当前没有的一律报错。label 里区分 proto3 `optional`（有存在性）与普通单值字段。
   - 当前 → 契约：当前描述符里每个消息、字段、枚举值都必须已在契约里。新加字段忘了跑 `update-contract --additive` 就红，错误信息给出要跑的命令。
   - `view.proto` 排除在外：`ViewPatch` 只在客户端进程内由 Rust 侧传给网页层，不落盘、不跨进程，改结构没有数据风险（方案 S8）。排除清单在 `iwork_proto::compat::EXCLUDED_FILES`，带理由。依赖进来的 `google/protobuf/*` 也不进契约。
2. **契约目录号**：`proto/compat/` 下最高的 `v<N>` 必须等于 `PROTOCOL_MAJOR`，且 `v<N>/contract.binpb` 存在。改了包名忘建新目录就红。
3. **样本解码**：每个 `.binpb` 先用生成的 Rust 类型解码再编码（生成类型认不出的字段会在这一步丢掉），再按描述符与 `.txtpb`、`.json` 逐值比对。样本数为 0 时测试失败，空集不算通过。
4. **样本只增不改**：登记表里每个构造函数的输出必须与磁盘上的 `.binpb` 逐字节相同；登记了没生成文件也红。
5. **持久事件**的每个 `DomainEvent` 变体至少有一个样本。
6. **废弃标记**由 `ade_retired_fields_are_explicit_in_the_descriptor` 独立核对，构建时的描述符必须能区分旧版变体与 ADE 入口。

比对函数本身的「两步测试」在 `crates/iwork-proto/src/compat.rs` 的单元测试里，用合成的描述符，不依赖本目录：C0 = `M{a=1}`；D1 = `M{a=1,b=2}` 扩充得 C1 且比对通过；D2 = `M{a=1,b=3}` 比对失败并点名 `M.b 编号 2 → 3`，扩充也拒绝；D3 = `M{a=1,b=2,c=3}` 报 c 不在契约里，扩充后通过。

TS 侧 `client/src/gen.test.ts` 对同一批 `.binpb` 用 protobuf-es 的 `fromBinary` 解码、`toJson` 输出，与 `.json` 比对，证明 Rust（protox + prost）与 TS（buf + protobuf-es）两条生成链路产出同一线格式。`.json` 用 proto3 canonical JSON 的默认约定：跳过默认值、lowerCamelCase 字段名、枚举写名字、64 位整数写字符串、`bytes` 写标准 base64、`Timestamp` 写 RFC 3339。

## 样本怎么加

```sh
cargo run -p iwork-proto --example dump-compat -- proto/compat/v1/samples
```

构造函数手写，在 `crates/iwork-proto/tests/support/builders.rs`，登记表在同目录 `mod.rs`（`sample_types!`）。每个关键消息至少一条，字段尽量填满，取值不用默认值（proto3 不编码默认值，样本就保护不到它）。

构造函数的结构体字面量写全字段、不用 `..Default::default()`：给已有样本的消息加字段后，测试代码先编译不过，指出哪些构造函数要看。旧构造函数里补默认值即可（默认值不编码，旧样本字节不变）。

样本只增不改：目标文件已存在且内容不同，`dump-compat` 拒绝写入（退出码 1）。加了新字段想保护它的取值，就写一个新的构造函数、追加到该类型列表的末尾，生成带新编号的样本；旧构造函数与旧样本都不动。

`.txtpb` 里的中文由 prost-reflect 写成八进制转义。prost-reflect 内部用 HashMap 存 map 字段，所以 `.txtpb`、`.json` 里 map 条目的顺序每次生成都可能不同：测试与 `dump-compat` 都按含义比（解析后比消息或 JSON 值），不逐字节比；TS 侧比 `.json` 也要用与键顺序无关的深比较。`.binpb` 逐字节比（生成代码的 map 是 BTreeMap，编码确定）。

## 旧库与旧客户端

- 同一主版本的旧库，在应用备份后执行 ADE 迁移。旧事件只读，映射追加到新投影。迁移标记与数据同事务。还原方法见[使用说明](../../README.md#备份和回退)。
- 不同主版本的库在副本上检查，保留备份并拒绝启动。原库和已有写前日志不得改变。测试见 `protocol_major_mismatch_refuses_with_status` 和 `scripts/drill-upgrade.sh`。
- 握手若发现主版本不一致，返回带双方版本的 `PROTOCOL_VERSION_MISMATCH` 并断开。判断在 `iwork_proto::handshake::check_hello`。客户端和后台分别测试两个方向。
- 主版本号、包名、契约目录号须一致。此后若要改变主版本，仍需为对应两个版本实现转换，核对事件信封、幂等记录、待投递内容、附件引用和重建投影，完成无损演练。
