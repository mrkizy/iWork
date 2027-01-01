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
