# 安装包界面测试

macOS 上用 Xcode 的应用托管测试。先在 client 下跑 `pnpm tauri build`，再回仓库根目录。需要桌面会话，已登录的真实 CLI，以及全新的测试目录。测试项目应独立建库，不能选用户的项目。只用未签发的本机构建作为宿主，不将测试目标编入应用。测试后台用包内的 `iwork-daemon`，以独立进程先行启动，保持自己的厂商环境。在另一轮冷启动中另验由桌面自己拉起后台。

```bash
export RUN=/tmp/iwork-$(date +%s)
python3 client/tests/packaged/run.py "$RUN" launch
```

原终端留着跑。在第二个终端设定同一个 RUN，等 `heartbeat.json` 出现。查看文本和控件后，按页面的可见名称操作。不要复用旧的步骤目录。

```bash
python3 client/tests/packaged/run.py "$RUN" dump | jq .page
python3 client/tests/packaged/run.py "$RUN" click '{"name":"设置"}' | jq .page.text
python3 client/tests/packaged/run.py "$RUN" shot
python3 client/tests/packaged/run.py "$RUN" finish
```

同名控件用 `tag` 和从 1 起的 `n`，部分匹配须给 `partial:true`。输入 `fill` 与选择 `select` 都用 `name` 和 `value`。粘贴附件用 `paste`、`name` 和 `file`。按键用 `key`，在 `value` 里给出按键，可另给 `ctrl`、`meta` 和 `shift`。每个步骤的输入、页面显示和截图在测试目录的 steps 子目录，导出前检查有无个人数据。XCTest 结果在 Tests.xcresult，离开前用 finish 正常结束。

长时间测试另跑 `caffeinate -i python3 client/tests/packaged/observe.py "$RUN" 490`。它每 30 秒记录两个 PID 与进程运行时长、常驻内存和 CPU，以及 WebKit 最近一次读到连接状态的时间。窗口响应样本超过 45 秒未更新会标为超时。检查样本是否中断、是否重启和任务记录完整性。完成一次测试后保留该目录，再开测试换目录。

## 跨版升级与回退（A-4、I-3、V-4）

在能检出 c25ae20 的仓库里运行。旧库由该版本的原始编码、提交、投影和事件落盘路径产生。它含两条项目对话、一条私聊、一次未完成的回合和已废弃的待处理项。临时目录下的测试仓库无远端。不要指向任何用户数据库。

```bash
export FIXTURE=/tmp/legacy-$(date +%s)
export RUN=/tmp/upgrade-$(date +%s)
python3 client/tests/packaged/upgrade.py seed "$FIXTURE"
IWORK_TEST_FIXTURE="$FIXTURE/original" python3 client/tests/packaged/run.py "$RUN" launch
```

在另一个终端使用同一组路径。先检查升级前后的原始事件、备份和投影。通过历史查看私聊、选择已登录厂商并在收件箱续接。任务必须读到第二条消息里的编号，成果中不应出现私聊内容。重新启动验证无重复任务和信件。回退只向临时目录新建的 rollback 子目录复制备份，使用基线程序重新打开并比较原表。

```bash
python3 client/tests/packaged/upgrade.py inspect "$FIXTURE" "$RUN"
python3 client/tests/packaged/run.py "$RUN" finish
python3 client/tests/packaged/upgrade.py rollback "$FIXTURE" "$RUN"
```

`IWORK_FAULT_TEST=1` 是可选的故障注入开关，仅对新启动的专用宿主有效。通过 `run.py "$RUN" crash` 向该副本的后台发送 SIGKILL，检查自动重连并将进程号和时间写入 faults.jsonl。长时间运行的宿主不启用这个开关。

## 窗口可见性和帧时

使用 `IWORK_BENCH_FIXTURE` 指定一个尚不存在的临时目录，运行 `cargo bench -p iwork-bench --bench ade` 产生 500 节点、10 万条历史的压力库。确认基准正常退出后，给这个单独生成的目录添加 `.synthetic-fixture` 空文件，像上面测试升级一样启动新宿主。打开任务树后，采集页面的刷新间隔、单次动作和动作后到下一次动画帧的时长。

```bash
python3 client/tests/packaged/run.py "$RUN" measure '{"test":"zoom","count":300}'
python3 client/tests/packaged/run.py "$RUN" metrics
```

`baseline` 不操作控件，`zoom` 连续点击缩放，`scroll` 在已打开的执行记录中上、下滚动，`type` 对空白输入框作不发送的输入和删除。后两项分别要求打开记录页、空输入框。仅用 `visible` 为真、`visibility` 为 visible、`hidden` 为 0、`complete` 为真、`changed` 等于 `target` 且没有 error 的样本。4 个或 16 个真实并发、负载与内存由外部观察，必须同时附上。脚本调度事件到下一帧只用作定位，硬件按键到显示的时间单独判断。锁屏、后台窗口的无样本不能作为零毫秒。用 `metrics '{"stop":true}'` 终止当前采样。宿主启动后可通过 `IWORK_LOG=info,iwork_agent_acp::contract=debug` 对应的后台日志核对 ACP 出站请求的类型与顺序，启动前设置变量。
