import { create } from "@bufbuild/protobuf";
import { fireEvent, screen, waitFor } from "@solidjs/testing-library";
import { expect, it, vi, afterEach } from "vitest";
import { AdeViewPatchSchema } from "../gen/iwork/v1/ade_pb";
import type { History } from "./model";
import { display, click, encode, sample } from "./test-kit";

function page(first: number, count: number): History {
  return {
    more: first > 1,
    items: Array.from({ length: count }, (_, i) => {
      const seq = first + i;
      return {
        seq,
        message: { id: "e" + seq, at: seq, role: "agent", text: "核实数据行 " + seq, files: [] },
      };
    }),
  };
}

function open() {
  click("任务树");
  click("测试任务1");
  click("执行记录");
}

it("T-13：进入详情前后同一条流式正文连续，封存时替换并在重开时只读历史", async () => {
  const board = sample(2);
  board.tasks.t1.created = 3;
  const { call, patch, change } = display(board);
  const send = (task: string, messageId: string, text: string) =>
    patch(create(AdeViewPatchSchema, { deltas: [{ task, messageId, role: "agent", text }] }));
  send("t1", "a", "读取");
  send("t2", "b", "其他任务的片段");
  open();
  send("t1", "a", "完成");
  expect(await screen.findByText("读取完成")).toBeInTheDocument();
  expect(screen.queryByText("其他任务的片段")).not.toBeInTheDocument();
  const message = { id: "a", text: "读取完成。", at: 1, files: [], role: "agent" };
  change("records", message.id, { task: "t1", message });
  expect(screen.queryByText("读取完成")).not.toBeInTheDocument();
  expect(screen.getAllByText(message.text)).toHaveLength(1);
  fireEvent.keyDown(document, { key: "Escape" });
  send("t1", "c", "关闭期间的后续内容");
  call.mockResolvedValueOnce({
    items: [{ seq: 1, message: { ...message, text: "历史里的正文" } }],
    more: false,
  });
  click("测试任务1");
  click("执行记录");
  expect(await screen.findByText("历史里的正文")).toBeInTheDocument();
  expect(screen.getByText("关闭期间的后续内容")).toBeInTheDocument();
  expect(screen.queryByText(message.text)).not.toBeInTheDocument();
});

// jsdom 没有布局。按 72px 的真实行高和窗口外两个占位元素模拟布局。
afterEach(() => vi.restoreAllMocks());
function layout(box: HTMLElement) {
  const height = (el: HTMLElement) => (el.hasAttribute("data-vrow") ? 72 : parseFloat(el.style.height) || 0);
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockImplementation(function (this: HTMLElement) {
    return height(this);
  });
  let head: Element | null = null;
  const offsets = new WeakMap<Element, number>();
  vi.spyOn(HTMLElement.prototype, "offsetTop", "get").mockImplementation(function (this: HTMLElement) {
    const first = box.querySelector("[data-vrow]");
    if (head !== first || !offsets.has(this)) {
      head = first;
      let top = 0;
      for (const node of box.children) {
        offsets.set(node, top);
        top += height(node as HTMLElement);
      }
    }
    return offsets.get(this) ?? 0;
  });
  Object.defineProperties(box, {
    clientHeight: { value: 400 },
    scrollHeight: { get: () => [...box.children].reduce((sum, el) => sum + height(el as HTMLElement), 0) },
  });
}

it("T-13 A-4：十万条历史用游标往前取，每次只挂载窗口内的记录", async () => {
  const warnings = vi.spyOn(console, "warn");
  const { call, view } = display(sample(1));
  call.mockImplementation(async (_, op, args) => {
    if (op !== "history") throw Error(op);
    return page(Number(args?.before || 100001) - 100, 100);
  });
  open();
  await screen.findByText("核实数据行 100000");
  expect(call).toHaveBeenCalledWith("query", "history", { id: "t1", before: 0 });
  expect(view.container.querySelectorAll(".timeline-row").length).toBeLessThan(70);
  expect(screen.queryByText("核实数据行 99901")).not.toBeInTheDocument();
  const box = screen.getByRole("log");
  layout(box);
  box.scrollTop = 0;
  fireEvent.scroll(box);
  await waitFor(() => expect(call).toHaveBeenCalledWith("query", "history", { id: "t1", before: 99901 }));
  await waitFor(() => expect(box.scrollTop).toBe(7200));
  expect(call).toHaveBeenCalledTimes(2);
  expect(screen.getByText("核实数据行 99901")).toBeInTheDocument();
  box.scrollTop = 0;
  fireEvent.scroll(box);
  await waitFor(() => expect(call).toHaveBeenCalledWith("query", "history", { id: "t1", before: 99801 }));
  await waitFor(() => expect(box.scrollTop).toBe(7200));
  box.scrollTop = box.scrollHeight - box.clientHeight;
  fireEvent.scroll(box);
  await screen.findByText("核实数据行 100000");
  expect(call).toHaveBeenCalledTimes(3);
  expect(view.container.querySelectorAll(".timeline-row").length).toBeLessThan(70);
  expect(warnings.mock.calls.flat().join(" ")).not.toContain("will never be disposed");
});

it("T-13：订阅快照更新时忽略上次未完成的历史请求", async () => {
  const b = sample(1);
  const { call, patch } = display(b);
  let finish!: (result: History) => void;
  const old = new Promise<History>((r) => {
    finish = r;
  });
  call.mockReturnValueOnce(old).mockResolvedValueOnce(page(1, 2));
  open();
  await waitFor(() => expect(call).toHaveBeenCalledTimes(1));
  patch(create(AdeViewPatchSchema, { diagnostic: "服务已停止" }));
  patch(create(AdeViewPatchSchema, { seq: 5n, snapshotJson: encode(b) }));
  finish(page(9, 1));
  await screen.findByText("核实数据行 2");
  expect(screen.queryByText("核实数据行 9")).not.toBeInTheDocument();
  expect(call).toHaveBeenCalledTimes(2);
});

it("T-13：刚提交的同编号最终记录替代增量，已持久化与较早的查询不重复显示", async () => {
  const { call, patch, change } = display(sample(1));
  let resolve!: (value: History) => void;
  call.mockReturnValueOnce(
    new Promise<History>((r) => {
      resolve = r;
    }),
  );
  open();
  await waitFor(() => expect(call).toHaveBeenCalledTimes(1));
  patch(
    create(AdeViewPatchSchema, { deltas: [{ task: "t1", messageId: "e2", role: "agent", text: "临时" }] }),
  );
  await screen.findByText("临时");
  const record = page(2, 1).items[0].message;
  change("records", "e2", { task: "t1", message: { ...record, text: "已经提交" } });
  resolve(page(1, 2));
  await screen.findByText("核实数据行 1");
  expect(screen.getAllByText("已经提交")).toHaveLength(1);
  expect(screen.queryByText("临时")).not.toBeInTheDocument();
  expect(screen.queryByText("核实数据行 2")).not.toBeInTheDocument();
});

it("T-13 R-6：原厂计划和子代理计划各自展示，导出也保留来源与正文", async () => {
  const { call, patch } = display(sample(1));
  const plan = { id: "p", text: "**先检查**", at: 1, files: [], role: "plan" };
  const child = { ...plan, id: "c", text: "并行检查", role: "subagent_plan" };
  call.mockImplementation(
    async (action) =>
      action === "save" || {
        items: [
          { seq: 1, message: plan },
          { seq: 2, message: child },
        ],
        more: false,
      },
  );
  open();
  expect((await screen.findByText("先检查")).tagName).toBe("STRONG");
  expect(screen.getByText("计划")).toBeInTheDocument();
  expect(screen.getByText("子代理计划")).toBeInTheDocument();
  patch(
    create(AdeViewPatchSchema, {
      deltas: [{ task: "t1", messageId: "d", role: "plan", text: "已退出计划模式" }],
    }),
  );
  expect(screen.getByText("已退出计划模式")).toBeInTheDocument();
  click("导出");
  await waitFor(() => expect(call.mock.calls.some(([action]) => action === "save")).toBeTruthy());
  const data = String(call.mock.calls.find(([action]) => action === "save")![2]?.text);
  expect(data).toContain("### 计划 ·");
  expect(data).toContain("### 子代理计划 ·");
  expect(data).toContain("**先检查**");
});

it("T-13 R-6：子会话与正文交错时保留两条完整记录", async () => {
  const { call, patch } = display(sample(1));
  open();
  await waitFor(() => expect(call).toHaveBeenCalledTimes(1));
  for (const [messageId, role, text] of [
    ["a", "agent", "编号 ABC"],
    ["b", "subagent", "校验通过"],
    ["a", "agent", "DEFG"],
  ]) {
    patch(create(AdeViewPatchSchema, { deltas: [{ task: "t1", messageId, role, text }] }));
  }
  await screen.findByText("编号 ABCDEFG");
  expect(screen.getByText("子代理输出")).toBeInTheDocument();
  expect(screen.getByText("校验通过")).toBeInTheDocument();
});

it("A-4：导出遍历所有页面，顺序和首尾均不依赖渲染窗口", async () => {
  const { call } = display(sample(1));
  call.mockImplementation(async (action, op, args) => {
    if (op !== "history") throw Error(op);
    if (action === "save") return true;
    return args?.before ? page(1, 100) : page(101, 100);
  });
  click("任务树");
  click("测试任务1");
  click("导出");
  await waitFor(() => expect(call.mock.calls.some(([action]) => action === "save")).toBeTruthy());
  const data = String(call.mock.calls.find(([action]) => action === "save")![2]?.text);
  expect([...data.matchAll(/核实数据行 (\d+)/g)].map((m) => Number(m[1]))).toEqual(
    Array.from({ length: 200 }, (_, i) => i + 1),
  );
});

it("T-13：读取失败可重试，错位游标没有覆盖此前的消息", async () => {
  const { call } = display(sample(1));
  call
    .mockRejectedValueOnce(Error("读取失败"))
    .mockResolvedValueOnce(page(2, 2))
    .mockResolvedValueOnce(page(2, 2))
    .mockResolvedValueOnce(page(1, 1));
  open();
  fireEvent.click(await screen.findByRole("button", { name: "重试读取" }));
  await screen.findByText("核实数据行 3");
  fireEvent.click(await screen.findByRole("button", { name: "加载更早记录" }));
  fireEvent.click(await screen.findByRole("button", { name: "重试读取" }));
  await screen.findByText("核实数据行 1");
  expect(screen.getAllByText("核实数据行 2")).toHaveLength(1);
  expect(screen.getAllByText("核实数据行 3")).toHaveLength(1);
  expect(call.mock.calls.filter(([, op]) => op === "history").map(([, , args]) => args?.before)).toEqual([
    0, 0, 2, 2,
  ]);
});

it("T-13 A-4：在目标页停留期间写入的旧记录不会排到最新一页后面", async () => {
  const { call, patch } = display(sample(1));
  click("任务树");
  click("测试任务1");
  const received = page(1, 300).items;
  patch(
    create(AdeViewPatchSchema, {
      changes: received.map(({ message }) => ({
        collection: "records",
        id: message.id,
        valueJson: encode({ task: "t1", message }),
      })),
    }),
  );
  call.mockResolvedValueOnce(page(201, 100));
  click("执行记录");
  await waitFor(() => expect(call).toHaveBeenCalledWith("query", "history", { id: "t1", before: 0 }));
  expect(screen.getAllByText("核实数据行 300")).toHaveLength(1);
  expect(screen.queryByText("核实数据行 200")).not.toBeInTheDocument();
});

it("T-13：离开执行记录时释放已封存的行，保留未结束的正文", async () => {
  const { call, change, patch } = display(sample(1));
  call.mockResolvedValueOnce(page(1, 1));
  open();
  await screen.findByText("核实数据行 1");
  const { message } = page(2, 1).items[0];
  change("records", message.id, { task: "t1", message });
  await screen.findByText("核实数据行 2");
  const send = (text: string) =>
    patch(create(AdeViewPatchSchema, { deltas: [{ task: "t1", messageId: "pending", role: "agent", text }] }));
  send("核实新");
  click("目标");
  send("数据");
  call.mockResolvedValueOnce(page(3, 100));
  click("执行记录");
  await screen.findByText("核实数据行 102");
  expect(screen.getAllByText("核实新数据")).toHaveLength(1);
  expect(screen.queryByText("核实数据行 2")).not.toBeInTheDocument();
  send("完毕");
  expect(screen.getByText("核实新数据完毕")).toBeInTheDocument();
});

it("T-13 A-4：查询与订阅跨越整页时，更早的提交不能跟在新消息后面", async () => {
  const { call, patch } = display(sample(1));
  let finish!: (page: History) => void;
  call.mockReturnValueOnce(
    new Promise<History>((resolve) => {
      finish = resolve;
    }),
  );
  open();
  await waitFor(() => expect(call).toHaveBeenCalledTimes(1));
  // 读取第一页期间，订阅先后送达更早一页、当前页以及快照之后的记录。
  patch(
    create(AdeViewPatchSchema, {
      changes: page(1, 201).items.map(({ message }) => ({
        collection: "records",
        id: message.id,
        valueJson: encode({ task: "t1", message }),
      })),
      deltas: [{ task: "t1", messageId: "new", role: "agent", text: "仍在输出" }],
    }),
  );
  finish(page(101, 100));
  await screen.findByRole("button", { name: "加载更早记录" });
  const shown = screen.getByRole("log").textContent!;
  expect(shown).toContain("核实数据行 200");
  expect(shown).not.toContain("核实数据行 100");
  expect(shown.indexOf("核实数据行 201")).toBeGreaterThan(shown.indexOf("核实数据行 200"));
  expect(shown.indexOf("仍在输出")).toBeGreaterThan(shown.indexOf("核实数据行 201"));
  call.mockResolvedValueOnce(page(1, 100));
  const box = screen.getByRole("log");
  layout(box);
  box.scrollTop = 0;
  fireEvent.scroll(box);
  await waitFor(() => expect(call).toHaveBeenCalledWith("query", "history", { id: "t1", before: 101 }));
  await waitFor(() => expect(box.scrollTop).toBe(7200));
  expect(screen.getAllByText("核实数据行 100")).toHaveLength(1);
  expect(screen.getAllByText("核实数据行 101")).toHaveLength(1);
  box.scrollTop = box.scrollHeight - box.clientHeight;
  fireEvent.scroll(box);
  await screen.findByText("核实数据行 201");
  expect(screen.getAllByText("仍在输出")).toHaveLength(1);
  expect(call).toHaveBeenCalledTimes(2);
});

it("T-13：在其他标签页封存的消息，返回时即使历史仍未返回也不显示残缺片段", async () => {
  const { call, change, patch } = display(sample(1));
  call.mockResolvedValueOnce(page(1, 1));
  open();
  await screen.findByText("核实数据行 1");
  patch(
    create(AdeViewPatchSchema, {
      deltas: [{ task: "t1", messageId: "e2", role: "agent", text: "未完成片段" }],
    }),
  );
  await screen.findByText("未完成片段");
  click("目标");
  change("records", "e2", { task: "t1", message: page(2, 1).items[0].message });
  let finish!: (value: History) => void;
  call.mockReturnValueOnce(
    new Promise<History>((resolve) => {
      finish = resolve;
    }),
  );
  click("执行记录");
  await waitFor(() => expect(call).toHaveBeenCalledTimes(2));
  expect(screen.queryByText("未完成片段")).not.toBeInTheDocument();
  finish(page(1, 2));
  await screen.findByText("核实数据行 2");
  expect(screen.getAllByText("核实数据行 2")).toHaveLength(1);
  expect(screen.queryByText("未完成片段")).not.toBeInTheDocument();
});

it("T-13 A-4：查询赶在订阅前面返回时，不把旧行短暂放到末尾", async () => {
  const { call, patch } = display(sample(1));
  let finish!: (value: History) => void;
  call.mockReturnValueOnce(
    new Promise<History>((resolve) => {
      finish = resolve;
    }),
  );
  open();
  await waitFor(() => expect(call).toHaveBeenCalledTimes(1));
  const push = (first: number, count: number) =>
    patch(
      create(AdeViewPatchSchema, {
        seq: BigInt(first + count - 1),
        changes: page(first, count).items.map(({ message }) => ({
          collection: "records",
          id: message.id,
          valueJson: encode({ task: "t1", message }),
        })),
      }),
    );
  push(98, 2);
  finish(page(101, 100));
  await screen.findByRole("button", { name: "加载更早记录" });
  expect(screen.queryByText("核实数据行 99")).not.toBeInTheDocument();
  push(100, 1);
  expect(screen.queryByText("核实数据行 100")).not.toBeInTheDocument();
  // 同一批里同时有页内记录和快照之后的新增项。
  push(101, 101);
  expect(screen.getAllByText("核实数据行 200")).toHaveLength(1);
  expect(screen.getAllByText("核实数据行 201")).toHaveLength(1);
  expect(screen.queryByText("核实数据行 100")).not.toBeInTheDocument();
});

it.each(["查询先到", "增量先到", "继续检查点", "封存先到"])(
  "T-13 A-4：%s，已封存的完整正文不被增量覆盖",
  async (phase) => {
    const { call, patch, change } = display(sample(1));
    let finish!: (data: History) => void;
    call.mockReturnValueOnce(
      new Promise<History>((resolve) => {
        finish = resolve;
      }),
    );
    open();
    await waitFor(() => expect(call).toHaveBeenCalledTimes(1));
    const data = page(1, 2);
    const last = data.items[1];
    const final = { ...last.message, text: "正文已经完整" };
    const delta = () =>
      patch(
        create(AdeViewPatchSchema, {
          deltas: [{ task: "t1", messageId: final.id, role: "agent", text: "正文已经" }],
        }),
      );
    const seal = () => change("records", final.id, { task: "t1", message: final });
    if (phase !== "查询先到") delta();
    if (phase === "封存先到") seal();
    data.items[1] = phase === "继续检查点" || phase === "封存先到"
      ? { seq: 0, message: { ...final, text: "正文" } }
      : { seq: last.seq, message: final };
    finish(data);
    await screen.findByText(data.items[0].message.text);
    if (phase === "查询先到") delta();
    const current = phase === "继续检查点" ? "正文已经" : final.text;
    expect(screen.getAllByText(current)).toHaveLength(1);
    expect(document.querySelectorAll('.timeline [data-key="e2"]')).toHaveLength(1);
    if (phase !== "封存先到") seal();
    expect(screen.getAllByText(final.text)).toHaveLength(1);
    expect(screen.queryByText("正文已经")).not.toBeInTheDocument();
  },
);
