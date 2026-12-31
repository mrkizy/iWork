import { fireEvent, screen, waitFor } from "@solidjs/testing-library";
import { expect, it, vi } from "vitest";
import { display, click, task, sample, letter } from "./test-kit";

it("R-4 T-2：已答问卷等名额时显示排队，失去答复入口，送达后恢复执行", () => {
  const b = sample(1);
  b.tasks.t1.form = "l1";
  b.letters.l1 = letter(1, "form");
  const { change } = display(b);
  click("任务树");
  const node = () => screen.getByRole("button", { name: "测试任务1" });
  expect(node()).toHaveTextContent("等你答复");
  expect(node()).toHaveTextContent("1 待答复");
  change("letters", "l1", { ...b.letters.l1, state: "answered", answered_at: 100 });
  expect(node()).toHaveTextContent("0 待答复");
  expect(node()).toHaveTextContent("排队中");
  const filter = (value: string) =>
    fireEvent.change(screen.getByLabelText("按状态筛选"), { target: { value } });
  filter("reply");
  expect(screen.getByText("没有符合条件的任务")).toBeInTheDocument();
  filter("queued");
  expect(node()).toHaveTextContent("排队中");
  filter("");
  fireEvent.click(node());
  expect(screen.queryByText("在收件箱回答厂商提问")).not.toBeInTheDocument();
  change("tasks", "t1", { ...b.tasks.t1, form: "" });
  expect(node()).toHaveTextContent("执行中");
});

it("T-1：后台 WebKit 暂停动画帧时，折叠后搜索能直接看到最后的节点", async () => {
  const b = sample(1);
  for (let n = 2; n <= 11; n++) b.tasks["t" + n] = task(n, { parent: "t1", root: "t1", depth: 2 });
  vi.stubGlobal("requestAnimationFrame", () => 1);
  vi.stubGlobal("cancelAnimationFrame", () => {});
  try {
    const { call } = display(b);
    click("任务树");
    const viewport = screen.getByRole("region", { name: "任务树画布" });
    Object.defineProperties(viewport, { clientWidth: { value: 720 }, clientHeight: { value: 720 } });
    for (let i = 0; i < 5; i++) click("缩小");
    click("折叠子任务");
    call.mockResolvedValueOnce(["t11"]);
    fireEvent.input(screen.getByLabelText("搜索任务和执行记录"), { target: { value: "测试任务11" } });
    await screen.findByText("测试任务11");
    click(/测试任务11/);
    await waitFor(() => expect(viewport.scrollTop).toBeGreaterThan(0));
    expect(screen.getByRole("button", { name: "测试任务11" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "测试任务11" }).parentElement).toHaveClass("marked");
  } finally {
    vi.unstubAllGlobals();
  }
});
it("A-2：剪贴板文件名和内容同时送达桌面，超限在读取前拒绝", async () => {
  const { io } = display();
  const bytes = new Uint8Array([0, 1, 254]);
  const f = {
    name: "接口.txt",
    type: "text/plain",
    size: bytes.length,
    arrayBuffer: vi.fn(async () => bytes.buffer),
  };
  const ref = { id: "1", name: f.name, mime: f.type, sha256: "1", size: bytes.length };
  const upload = vi.fn(async () => ref);
  io.upload = upload;
  const input = screen.getByLabelText("说出想法");
  fireEvent.paste(input, { clipboardData: { files: [f] } });
  await screen.findByText(f.name);
  expect(upload).toHaveBeenCalledWith(bytes, f.name);
  const oversized = { ...f, size: 20 * 1024 * 1024 + 1 };
  fireEvent.paste(input, { clipboardData: { files: [oversized] } });
  await screen.findByText(/20 MB/);
  expect(f.arrayBuffer).toHaveBeenCalledTimes(1);
  expect(upload).toHaveBeenCalledTimes(1);
});
it("A-1：未纳管文件夹的错误详情保留一键初始化，修改路径要重新检测", async () => {
  const { call } = display();
  click("项目");
  fireEvent.click(screen.getByText("添加项目"));
  const path = screen.getByLabelText("目录路径");
  fireEvent.input(path, { target: { value: "/tmp/empty" } });
  call.mockRejectedValueOnce({
    code: "INVALID_ARGUMENT",
    message: "需要初始化",
    details: { reason: "initialization_required" },
  });
  click("添加");
  await screen.findByRole("button", { name: "初始化并添加" });
  fireEvent.input(path, { target: { value: "/tmp/second" } });
  expect(screen.queryByRole("button", { name: "初始化并添加" })).not.toBeInTheDocument();
  call.mockRejectedValueOnce({
    code: "INVALID_ARGUMENT",
    message: "需要初始化",
    details: { reason: "initialization_required" },
  });
  click("添加");
  fireEvent.click(await screen.findByRole("button", { name: "初始化并添加" }));
  await waitFor(() =>
    expect(
      call.mock.calls.some(([, op, args]) => op === "init_project" && args?.path === "/tmp/second"),
    ).toBe(true),
  );
});
it("R-6 I-10：总入口厂商问题归入选择信，带标题的多选逐项原样返回", async () => {
  const b = sample(0);
  b.letters.f = {
    id: "f",
    task: "orchestrator",
    kind: "form",
    state: "pending",
    source: "runtime",
    title: "确认环境",
    created: 1,
    answer: null,
    answered_at: null,
    files: [],
    body: {
      message: "部署至哪些环境？",
      requestedSchema: {
        required: ["zones"],
        properties: {
          zones: {
            title: "环境",
            type: "array",
            items: {
              type: "string",
              anyOf: [
                { const: "local", title: "本机" },
                { const: "test", title: "测试机" },
              ],
            },
          },
          hold: { type: "boolean", title: "等候", default: true },
        },
      },
    },
  };
  const { call } = display(b);
  click(/收件箱/);
  fireEvent.change(screen.getByLabelText("按类型筛选"), { target: { value: "choice" } });
  expect(screen.getByText("部署至哪些环境？")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "查看任务树" })).not.toBeInTheDocument();
  const option = screen.getByRole("option", { name: "测试机" }) as HTMLOptionElement;
  option.selected = true;
  fireEvent.change(option.parentElement!);
  fireEvent.keyDown(document, { key: "Enter", ctrlKey: true });
  await waitFor(() =>
    expect(call).toHaveBeenCalledWith(
      "command",
      "reply",
      expect.objectContaining({
        id: "f",
        answer: expect.objectContaining({ action: "accept", fields: { hold: true, zones: ["test"] } }),
      }),
    ),
  );
});

it("R-6 I-2：不回答不会提交编辑了一半的表单或厂商默认值", async () => {
  const b = sample(1);
  b.letters.f = {
    id: "f",
    task: "t1",
    kind: "form",
    state: "pending",
    source: "runtime",
    title: "手册语言",
    created: 1,
    answer: null,
    answered_at: null,
    files: [],
    body: {
      message: "手册使用哪种语言",
      requestedSchema: {
        properties: {
          extra: { title: "补充说明", type: "string" },
          locale: { title: "语言", type: "string", default: "zh", enum: ["zh", "en"] },
        },
      },
    },
  };
  const { call } = display(b);
  click(/收件箱/);
  fireEvent.input(screen.getByLabelText("补充说明"), { target: { value: "写到一半" } });
  click("不回答");
  await waitFor(() =>
    expect(call).toHaveBeenCalledWith(
      "command",
      "reply",
      expect.objectContaining({
        id: "f",
        answer: expect.objectContaining({ action: "decline", fields: null }),
      }),
    ),
  );
});

it("I-1 R-6：已答复的厂商选择题显示原始选项名", () => {
  const b = sample(1);
  b.letters.f = {
    id: "f",
    task: "t1",
    kind: "form",
    state: "answered",
    source: "runtime",
    title: "文档选项",
    created: 1,
    answer: { action: "accept", fields: { locale: "en", footer: false }, files: [], text: "", selected: [] },
    answered_at: 2,
    files: [],
    body: {
      message: "手册使用哪种语言",
      requestedSchema: {
        properties: {
          locale: {
            title: "手册语言",
            type: "string",
            oneOf: [
              { const: "zh", title: "中文" },
              { const: "en", title: "英文" },
            ],
          },
          footer: { title: "页脚", type: "boolean" },
        },
      },
    },
  };
  display(b);
  click(/收件箱/);
  click("全部");
  expect(screen.getByText("英文")).toBeInTheDocument();
  expect(screen.getByText("否")).toBeInTheDocument();
  expect(screen.queryByText("通过")).not.toBeInTheDocument();
});

it("V-4：首次续接前可为旧库未完成任务选择已登录的厂商", async () => {
  const b = sample(1);
  b.tasks.t1 = task(1, { migrated: true, session: "", vendor: "claude", status: "blocked", wait: "reply" });
  const { call } = display(b);
  click("任务树");
  click("测试任务1");
  click("更换模型");
  const selector = screen.getByRole("combobox", { name: "厂商" });
  expect(selector).toBeEnabled();
  fireEvent.change(selector, { target: { value: "codex" } });
  click("保存");
  await waitFor(() =>
    expect(call.mock.calls.some(([, op, args]) => op === "set_model" && args?.vendor === "codex")).toBe(true),
  );
});
