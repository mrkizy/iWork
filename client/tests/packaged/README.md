# 安装包界面测试

## 首次运行冒烟

macOS 上先从 `client/` 执行 `pnpm tauri build` 生成未签发的应用包。回到仓库根目录后运行以下命令。先进入 `client/` 让 Corepack 选中项目指定的 pnpm 版本。测试身份只传给这条命令，避免修改自己的 Git 配置。

```bash
(
  cd client &&
  GIT_AUTHOR_NAME='iWork CI' GIT_AUTHOR_EMAIL='ci@localhost' \
  GIT_COMMITTER_NAME='iWork CI' GIT_COMMITTER_EMAIL='ci@localhost' \
  pnpm e2e:webview
)
```

脚本使用临时目录，经过界面确认后初始化示例仓库，再从首次提交读回文件。缺少显式身份时，应用会撤回新建的 `.git` 并提示“没有配置提交身份”。这时脚本可能报“未出现 example”。要确认这项测试通过，须核对整条命令的退出码，宿主单独输出 `TEST EXECUTE SUCCEEDED` 只说明 XCTest 成功结束。

## 交互与故障演练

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

使用 `IWORK_BENCH_FIXTURE` 指定一个尚不存在的临时目录，运行 `cargo bench -p iwork-bench --bench ade` 产生 500 节点、10 万条历史的压力库。样本默认使用 Codex。专门验证 Claude Code 的主机在生成时指定 `IWORK_BENCH_VENDOR=claude`，每台主机使用独立样本。基准会检查全部节点已经阻塞并核对厂商。确认基准正常退出后，给这个单独生成的目录添加 `.synthetic-fixture` 空文件，像上面测试升级一样启动新宿主。打开任务树后，采集页面的刷新间隔、单次动作和动作后到下一次动画帧的时长。

```bash
python3 client/tests/packaged/run.py "$RUN" measure '{"test":"zoom","count":300}'
python3 client/tests/packaged/run.py "$RUN" metrics
```

`baseline` 不操作控件，`zoom` 连续点击缩放，`scroll` 在已打开的执行记录中上、下滚动，`type` 对空白输入框作不发送的输入和删除。后两项分别要求打开记录页、空输入框。仅用 `visible` 为真、`visibility` 为 visible、`hidden` 为 0、`complete` 为真、`changed` 等于 `target` 且没有 error 的样本。4 个或 16 个真实并发、负载与内存由外部观察，必须同时附上。脚本调度事件到下一帧只用作定位，硬件按键到显示的时间单独判断。锁屏、后台窗口的无样本不能作为零毫秒。用 `metrics '{"stop":true}'` 终止当前采样。宿主启动后可通过 `IWORK_LOG=info,iwork_agent_acp::contract=debug` 对应的后台日志核对 ACP 出站请求的类型与顺序，启动前设置变量。

### macOS 按键至窗口绘制（T-13）

在专用测试窗口打开任务的“执行记录”，确保“插话”输入框为空，窗口在前台且输入法可直接输入拉丁字母。大样本先确认第 99999 行在视口。由与其他操作相同的驱动依次执行，避免多进程争用步骤号。

```bash
cd client/tests/packaged
python3 run.py "$RUN" native-typing '{"count":150}' > "$RUN/key-timing.json"
python3 native_timing.py "$RUN/key-timing.json"
python3 -m unittest test_frames test_native_timing
```

只向这个窗口发按键，全程不按发送。每条回执含输入区左上角灰度像素，保留原件核对。统计程序检查前台、受信事件、时钟和字符变化，分别给出中间 150 个按键和含前后缀的全部结果。没有看见字形、窗口被遮挡或时钟不一致时保留失败样本。见[输入计时决定](../../../docs/decisions/0061-visible-input.md)。

### 可见正文与实际接收时间（T-13）

只在专用合成测试项目使用。启动托管宿主前设置 `IWORK_LOG=info,iwork_agent_acp::latency=debug`。选一个只执行一轮的任务，在任务的执行记录页开始测量。约定厂商在独立进度消息里输出几个唯一的公开标记。实际内容由任务决定，屏幕上要能看见它们。

```bash
python3 run.py "$RUN" stream-start '{"markers":["CASE01","CASE02"]}'
# 记录开始时的 step，期间保持本任务正文可见，等两个标记都出现。
python3 run.py "$RUN" stream-end
# 记录结束时的 step，等该任务的一轮执行完整结束、所有消息封存。
python3 stream_timing.py "$RUN" "$TASK_ID" "$BEGIN_STEP" "$END_STEP"
python3 -m unittest test_stream_timing
```

开始和结束的原始回执都留在 `steps/` 里。每个标记连续两帧出现在主会话的可见正文区域且未被遮挡，才记录可见时间。校验器检查该任务所有公开正文与单条连接的片段长度、边界、次序和时钟，重名或候选不唯一时拒绝计算。接收前后两个时点使用同一台主机。见[计时设计](../../../docs/decisions/0062-stream-time.md)。

## 答复与下一回合（I-5、R-4、V-4、AC19）

只使用独立测试项目和无敏感内容的合成问题。用 `IWORK_LOG=info,iwork_agent_acp::wake=debug,iwork_agent_acp::latency=debug` 启动后台，保留原始步骤和单调有序的本机日志。在输入框选择厂商和模型，让运行时依次发普通信、发原生问卷、按两个回答开发并提交。等每项真的在收件箱可答后再点选。核对问题、任务、回合、答案、工具效果、交付和手工合入的目标分支。没有发出原生问题时不计入该类样本。

以界面提交答复为起点，同一连接刷新新提示或原生答复为终点。按计时精度给出上下界，分开记录复用、超过两分钟后再答和换模后再答。核实旧连接已释放，新连接以原会话恢复，实际报告的模型与选择吻合。真实四路和十六路并发另测，单路不作替代。保留原始耗时，只有能证明属于外部 CLI 的时间才可单列扣除。等待整个适配器的时间不能全扣。详见[计时边界](../../../docs/decisions/0066-answer-time.md)和[连接生命周期](../../../docs/decisions/0067-idle-session.md)。

## 并发、排队、工作区与合入（R-3、T-5、T-7、AC19）

在独立的空测试宿主上运行，需要已登录的 Codex 和足够额度。一个批次占用上限加一项，共 5 或 17 个独立任务。每项实现一段独立的文本处理逻辑，测试脚本用同步点使第一组的工作时段重叠。同步最长 190 或 450 秒，超时不阻止运行功能断言，达到目标并发只能由采样证实。脚本会使用完整权限，勿拿外来仓库或其他用户环境测试。先从 4 开始，确认完成后再跑 16。

```bash
export N=4
export LABEL=day
cd client/tests/packaged
python3 resources.py "$RUN" "$LABEL" --seconds 1400 &
python3 load.py "$RUN" "$N"
```

在界面检查所有任务的交付、差异和独立工作区，确认可合入。下列命令复查专用项目、分支、每项唯一的新增文件和单项测试。逐次核对界面上的标题、版本号和文件名，点击「通过并合入」并检查结果提交的祖先关系。最后在测试库主分支做全量复测。脚本没有产品数据库写权限。只读查询和进程采样存在时差，故保留原始样本与队列证据。

```bash
touch "$RUN/$LABEL.stop"
wait
python3 resources.py "$RUN" "$LABEL" --summary
python3 land_load.py "$RUN" "$N"
```

资源采样覆盖测试宿主、后台及可确定的后代。并发数要求有效回合、适配器以及各自直接启动的 Codex 同时存在，登录探测不计。macOS 的独立 WebKit 进程可能不在客户端进程树内，原生进程的 RSS 不能当作窗口总量。

## Linux 原生窗口（O-8、A-4、A-6）

仅限已安装测试包的独立 Linux 测试账号。使用 Python 3 的 pyatspi、Gdk 3 绑定以及 openbox、Xvfb、xterm、xdotool、dbus-run-session，保留系统默认英文文件保存框和默认全局快捷键。测试账号不要运行其他应用。将旧版合成库原件所在目录作为 FIXTURE，RUN 取全新目录。下列程序使用应用的公开无障碍控件，真实按键经过 X11，既不加载 GTK 测试模块也不向网页注入脚本。

```bash
xvfb-run -a -s "-screen 0 1440x900x24 -nolisten tcp" dbus-run-session -- \
  python3 linux.py "$RUN" /opt/iwork "$FIXTURE/original" --native --installed
```

另开终端，等测试副本迁移完成。在同一个目录运行下列命令。保存文件在测试工作目录，截图和回执在 RUN 下。

```bash
source "$RUN/display"
python3 linux_native.py "$RUN" >"$RUN/check.jsonl"
python3 linux_files.py "$RUN" >"$RUN/files.jsonl"
touch "$RUN/stop"
```

## Linux 原生附件与项目拖放（A-1、A-2、AC33、AC34）

上面第二个脚本在同一隔离桌面和测试目录内运行。另需 xclip、GTK 3 Python 绑定、Git 已配置的测试身份以及桌面上未被其他窗口遮挡的 iWork 输入框。不会配置当前用户的提交身份。用系统文件框选中普通文本、恰好 20 MiB 和再多一个字节的文件，通过外部 GTK 窗口向 iWork 拖入含中文与空格的文件，再从系统剪贴板粘贴 PNG、本机文件与普通文字。上传成功不仅检查界面文件名，还核对测试目录中制品的路径摘要及每个字节。拒绝超限时保留 size-over.png 供检查。最后拖入目录、确认初始化，并从版本库的首次提交读回原始测试内容。

## 原生问卷、插话、表格和列表恢复（R-6、I-3、T-13、O-5、O-7）

在 macOS 上用专门的空测试宿主，Codex 需已登录。每条命令在仓库根目录运行。在一个终端设置新的 RUN，执行下面的启动命令。

```sh
IWORK_FAULT_TEST=1 python3 client/tests/packaged/run.py "$RUN" launch
```

等 heartbeat.json 出现，在另一个终端对同一目录运行下列命令。

```sh
python3 -u client/tests/packaged/recovery.py "$RUN"
python3 client/tests/packaged/run.py "$RUN" finish
```

脚本创建专用项目和两个任务，先在未答原生问题时强制结束后台，等原问题与续接信同时出现，回答原问题。另一个任务在 40 秒命令执行中连续插话，再连续发两条入口查询并第二次强杀。验收和合入都使用界面。保留运行目录里的 faults.jsonl、五份 line 文本、listBefore 和 listAfter、截图、主分支和任务分支。脚本检查指定顺序、唯一性和回执，不能保证模型一定使用原生工具或严格遵从输出格式。没有实际走到的分支不能判通过，失败时保留原始证据并检查执行记录。

## 关窗后执行、客户端退出后执行与重开（FR12、AC10）

另建新 RUN，按上一节的两个终端操作，启动时只设置 IWORK_REOPEN_TEST=1。不能和强杀选项共用。

```sh
IWORK_REOPEN_TEST=1 python3 client/tests/packaged/run.py "$RUN" launch
```

```sh
python3 -u client/tests/packaged/lifecycle.py "$RUN"
python3 -u client/tests/packaged/history.py "$RUN"
python3 client/tests/packaged/run.py "$RUN" finish
```

脚本在任务运行中通过 AppKit 关窗，检查隐藏前后状态，再退出第一个宿主。测试命令只有在关窗和确认客户端进程消失之后，才能依次写出两个回执。只读核对客户端不在时已产生的验收信。第二次打开同一份包，核对进程号、同一后台、信件与文件，再在界面通过并合入。前后的操作分别在 first-steps 和 steps，时序在 lifecycle.jsonl。两次 XCTest 都要正常结束。

`history.py` 接着检查 A-4。用执行记录里的命令编号搜索刚才的任务，经界面删除记录后再查。接着创建一个新任务，选「通过但不合入」并重复检查。比较删除前后的项目提交、所有分支、文件摘要和未合入工作区。对本次测试产生的两个 Codex 会话，按任务记录的会话编号定位，仅读取文件系统属性，记录时用编号的摘要。检查结果保存在 history-*.json。导出由 Linux 真实保存面板用例另验。

## 核对长稳记录（AC10、AC19）

```sh
python3 client/tests/packaged/stability.py "$RUN" "$TEST_REPOSITORY" > "$RUN/snapshot.json"
```

TEST_REPOSITORY 取本次使用的独立项目根目录。可在结束前后各取一份记录。停机、确认 WAL 已收起后加 --closed。脚本不会启动任务或运行仓库里的代码。它读取 uptime.csv 和专用库，对事件逐条检查序号并取摘要，检查数据库完整性与外键，验证所选仓库中每份已合入代码交付的版本都是当前 HEAD 的祖先，并列出每份交付涉及的文件。

核对时要同时查看 8 小时的实际跨度、采样间隔、进程号和状态、窗口心跳、首末样本、首末 20 个样本的中位数和最后 20 个样本的平均 CPU。取 CPU 前先确认该时段没有任务运行。客户端 RSS 只覆盖原生进程。不能把提交个数直接当成独立开发任务数。还需复核对应任务的目标、实际代码、测试和交付，并将两个版本的长稳结果分开。

带性能数据的 macOS 回执还会记录 `display`，来源仅限测试窗口对应的屏幕。核对屏幕编号、逻辑尺寸、最大帧率、在线与唤醒状态，测试应用是否在前台，窗口能否接收按键，以及整个 WebView 是否在同一块屏幕范围内。最大帧率不代表实际帧率。缺少屏幕信息时不可判为可见窗口的按键实测。

## macOS 启动与恢复（T-13、AC10）

使用上述由 ade 基准生成的独立压力库，保持测试窗口在前台。RUN 必须是未使用的路径，APP 指向完整的 macOS 发布应用。

```bash
IWORK_TEST_FIXTURE="$FIXTURE" python3 -B client/tests/packaged/startup.py "$RUN" "$APP"
```

从客户端首次启动后台算起，一共打开五次。持久进程每次均校验路径、PID 和创建时刻。记录 `startup.jsonl` 和每个窗口的 `launch-N.json`、`launch-N.png`。首行的 `time_ms` 是后台从进程创建至 Ready，`from_launch_ms` 从首次客户端进程创建计时，`client.time_ms` 包括首次安装检查、冷启动与真实按键回显。后四行的 `time_ms` 是后台运行时重开到原场景显示并实测输入可用的时间。任何一次重开超过一秒、后台冷启动超过一秒、项目或未读数不符、缺少可见字形等都报错。保留首开整体时间，不与后台已运行时的样本混算。

## Linux 发布视图基准（T-1、T-13、AC19）

在 Linux 的单独测试账号下使用上述由 ade 基准生成并标记的压力库。先生成发布目录。除了打包依赖外还需要 xvfb、xauth、xdotool、openbox、dbus-x11。

```sh
python3 -m unittest discover -s client/tests/packaged -p 'test_*.py' -v
xvfb-run -a -s "-screen 0 1440x900x24 -nolisten tcp" dbus-run-session -- \
  python3 client/tests/packaged/frames.py "$RUN" target/release/dist/linux/iwork "$IWORK_BENCH_FIXTURE"
```

使用带身份检查的独立测试宿主。脚本先核对 500 个任务和 100,000 条历史，依次取空载、连续按钮缩放、反复打开详情并切换到执行记录、记录滚动和文字输入样本。每次切换记录从点节点开始，最后一行处于视口中且到达下一帧才结束。输入时间从脚本派送输入事件到下一帧回调。不会从测量值里扣掉空载开销。

原始数组保存在 steps 下，frames.json 有最近秩分位数和超出参考阈值的清单。没有采满或不可见时基准报错。CI 在摘要列出分位数，在日志和摘要标出超限。只有真实运行时下全部指标达标才满足性能验收。不能把此项空载诊断当成 4、16 并发证明。
