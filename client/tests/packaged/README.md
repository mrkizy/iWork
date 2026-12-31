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
