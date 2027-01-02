# 任务历史与流式提交的并发复核（A-4、T-13、AC19）

[读取规则](../decisions/0078-history-snapshot.md)修复一次分页查询的时间差。现有 88 项表的送测包仍是 `4d6de3c7`。下面是工程复核，未替代同一提交的独立整轮验收。

## 失败和复现

打开某个任务的第一页时，如果正文恰好在两次查询之间由流式检查点转为已提交记录，原先的单次查询可能返回空列表。重新打开可以看到正文，存储中没有丢失该事件。原版的检查点读取还会解码无关任务的正文。判断有没有更早的一页也需要解码那一页的第一条记录。

以两条连接打开同一份隔离样本，在读取检查点的语句准备阶段，让另一个连接实际提交。旧查询在这个时点既读不到检查点也读不到正文。另两例仅在临时测试库中注入错误数据，验证损坏的另一任务或更早记录是否影响当前页。三例在保留原调用顺序的对照中都失败。修复后逐项通过。

| 测试 | 核对内容 |
| --- | --- |
| `a4_reading_across_a_commit_sees_the_pending_or_the_sealed_message_once` | 提交跨越阅读时，当前页仍有原检查点，下次读取只有一份封存正文 |
| `a4_history_keeps_arrival_order_and_reads_only_the_requested_task` | 跨任务隔离、更新顺序、损坏报告、游标与失败后连接状态 |
| `a4_more_is_a_cursor_check_and_does_not_decode_the_next_page` | 不解码更早一页即可判断还有记录，真正读取时仍报告错误 |
| `a4_byte_limited_pages_advance_without_dropping_or_repeating_a_record` | 触及字节限制时继续使用原游标，往前翻页不重不漏 |
| `t13_a4_only_the_latest_history_page_includes_live_messages` | 经后台查询入口验证序号、正文、未完成项、上一页和空页的返回格式 |

```sh
cargo test --locked -p iwork-store --lib --test ade
cargo test --locked -p iwork-daemon --lib ade::
lockf /tmp/iwork-heavy-test.lock cargo test --locked -p iwork-daemon --lib ade::signals::tests::v2_stream_cost -- --exact --ignored --nocapture
cargo clippy --locked -p iwork-store -p iwork-daemon --all-targets -- -D warnings
```

## 读取开销

同一台 Mac 用 5 份相同的独立合成库副本，500 个任务、100,000 条历史及 428 封待办。每轮 6 种场景，每种交替顺序运行 104 对，保留前 4 对预热，统计之后 100 对。每对都核对 JSON 返回值，3,120 对语义相同。下表为每种场景的 500 对，单位微秒，每格为中位数和最近秩 P95。程序使用同一个优化构建，依次计入打开只读连接、查询、解码、生成 JSON 和关闭连接。

| 未完成消息数与每条大小 | 第一页原值 | 第一页修复后 | 第二页原值 | 第二页修复后 |
| --- | ---: | ---: | ---: | ---: |
| 0 | 764.0 / 1088.6 | 717.6 / 952.9 | 773.2 / 1179.0 | 735.2 / 1097.8 |
| 4 × 8 KiB | 535.9 / 1869.5 | 490.4 / 1638.0 | 718.3 / 1931.7 | 673.3 / 1776.3 |
| 16 × 64 KiB | 1125.8 / 3864.3 | 796.6 / 2207.2 | 900.6 / 1947.3 | 842.3 / 1767.8 |

各条未完成消息分属不同任务，只有一条来自当前任务。这里没有启动厂商进程或测量可见窗口，不能将这些数字用作并发档的实屏判定。同样，独立的 5 对存储实验未观察到连接主动释放 SQLite 页缓存能减少 macOS 进程物理占用，没有将这种做法引入程序。
