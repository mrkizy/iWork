import { fireEvent, screen, waitFor } from "@solidjs/testing-library";
import { expect, it } from "vitest";
import { sample, letter, display, click, task } from "./test-kit";
import { forest, layout, visible } from "./layout";
import { blank } from "./model";

it("A-1 FR19：仅查询已登记的项目编号，换目录后迟到的识别结果不能覆盖新路径", async () => {
  const b = sample();
  const { call, change } = display(b);
  let first!: (names: string[]) => void;
  call.mockImplementationOnce(() => new Promise<string[]>((done) => (first = done)));
  click("项目");
  await waitFor(() => expect(call).toHaveBeenCalledWith("query", "project_files", { id: "p" }));
  call.mockResolvedValueOnce(["AGENTS.md", "REVIEW.md", ".iwork/"]);
  change("projects", "p", { ...b.projects.p, path: "/tmp/moved" });
  const label = "已识别 AGENTS.md、REVIEW.md、.iwork/";
  await screen.findByText(label);
  first(["REVIEW.md"]);
  await Promise.resolve();
  expect(screen.getByText(label)).toBeInTheDocument();
  change("projects", "p", { ...b.projects.p, missing: true });
  expect(screen.queryByText(label)).not.toBeInTheDocument();
  expect(call).toHaveBeenCalledTimes(2);
});

it("FR19：识别失败只在相应项目卡片诊断，不阻止移除", async () => {
  const { call } = display();
  call.mockRejectedValueOnce({ message: "无法检查根目录" });
  click("项目");
  await screen.findByText(/无法检查根目录/);
  expect(screen.getByRole("button", { name: "移除" })).toBeEnabled();
});

it("O-1 O-5 O-8：打开即收想法，同一入口在处理时再送一条，快捷键回到输入框", async () => {
  const b = blank(),
    { call, focus, change } = display(b);
  const input = screen.getByLabelText("说出想法");
  expect(screen.getByText("添加第一个项目")).toBeInTheDocument();
  for (const text of [" 第一条原话 ", "继续处理第二条"]) {
    fireEvent.input(input, { target: { value: text } });
    fireEvent.keyDown(input, { key: "Enter", isComposing: true });
    expect(input).toHaveValue(text);
    fireEvent.keyDown(input, { key: "Enter" });
    await waitFor(() => expect(input).toHaveValue(""));
    expect(call).toHaveBeenLastCalledWith("command", "submit_idea", { text, files: [] });
    change("reception", "", { ...b.reception, current: "a", queue: ["b"] });
  }
  expect(call).toHaveBeenCalledTimes(2);
  expect(screen.getByText(/还有 1 条/)).toBeInTheDocument();
  click("设置");
  focus();
  await waitFor(() => expect(screen.getByLabelText("说出想法")).toHaveFocus());
});
it("V-1 R-3 R-7 A-3：不可用厂商不能选，缺失额度明确，设置等待后台订阅", async () => {
  const { call } = display();
  click("设置");
  expect(screen.getByRole("option", { name: /请先登录/ })).toBeDisabled();
  expect(screen.getAllByText(/账户额度\s+—/)).toHaveLength(2);
  expect(screen.getByText(/实际模型\s+actual/)).toBeInTheDocument();
  fireEvent.input(screen.getByLabelText("并发上限"), { target: { value: "16" } });
  click("保存设置");
  await waitFor(() =>
    expect(call).toHaveBeenCalledWith(
      "command",
      "settings",
      expect.objectContaining({ parallel: 16, vendor: "codex" }),
    ),
  );
});
it("I-1 I-5 I-6 I-7 I-10：多任务下切换、键选与回复，只由事件更新待答复数", async () => {
  const b = sample();
  b.letters.l1 = letter(1, "confirm", {
    situation: "兼容原格式",
    question: "继续保留吗？",
    impact: "影响旧版",
  });
  b.letters.l2 = letter(2, "choice", {
    situation: "挑一种",
    options: [
      { name: "甲", effect: "兼容", cost: "体积大" },
      { name: "乙", effect: "高效", cost: "迁移" },
    ],
    recommendation: "乙",
    rationale: "更快",
    impact: "暂停",
  });
  b.letters.l3 = letter(3, "notice", { text: "项目迁移完成" });
  const { call, change } = display(b);
  click(/收件箱/);
  expect(screen.getByText("2 封待答复")).toBeInTheDocument();
  expect(
    screen.getAllByRole("option", { selected: true }).some((e) => e.textContent?.includes("请决定1")),
  ).toBe(true);
  expect(screen.getByText("继续保留吗？")).toBeInTheDocument();
  fireEvent.keyDown(document.body, { key: "ArrowDown" });
  expect(screen.getByText("推荐「乙」")).toBeInTheDocument();
  fireEvent.keyDown(document.body, { key: "2" });
  fireEvent.keyDown(document.body, { key: "r" });
  const field = screen.getByLabelText("回复内容");
  expect(field).toHaveFocus();
  fireEvent.input(field, { target: { value: "采用乙" } });
  fireEvent.keyDown(field, { key: "Enter", ctrlKey: true });
  fireEvent.keyDown(field, { key: "Enter", ctrlKey: true });
  await waitFor(() => expect(call).toHaveBeenCalledTimes(1));
  expect(call).toHaveBeenCalledWith("command", "reply", {
    id: "l2",
    answer: { action: "", text: "采用乙", selected: [1], fields: null },
    files: [],
  });
  expect(screen.getByText("2 封待答复")).toBeInTheDocument();
  change("letters", "l2", { ...b.letters.l2, state: "answered" });
  expect(screen.getByText("1 封待答复")).toBeInTheDocument();
  click("通知");
  click("标为已读");
  expect(call).toHaveBeenLastCalledWith("command", "read_letter", { id: "l3" });
  expect(screen.queryByLabelText("回复内容")).not.toBeInTheDocument();
});
it("T-1 T-2 T-12：500 个节点的折叠布局、可视范围、逐层用量和待答复统计", () => {
  const all = [task(1)];
  for (let i = 2; i <= 500; i++)
    all.push(
      task(i, {
        parent: i <= 50 ? "t1" : "t" + (2 + (i % 49)),
        root: "t1",
        depth: i <= 50 ? 2 : 3,
        status: i === 2 ? "completed" : "queued",
      }),
    );
  const stats = forest(all, [letter(1, "confirm"), letter(1, "notice")]);
  const root = stats.get("t1")!;
  expect(root).toMatchObject({ total: 5500, done: 1, replies: 1 });
  const a = layout(root, new Map()),
    b = layout(root, new Map([["t2", false]]));
  expect(a.nodes.length).toBeLessThan(500);
  expect(b.nodes).toHaveLength(500);
  expect(b.links).toHaveLength(499);
  const items = visible(b, { x: 0, y: 0, w: 820, h: 600 }, 1);
  expect(items.length).toBeLessThan(30);
  expect(items.length).toBeGreaterThan(1);
  expect(new Set(b.nodes.map((n) => n.x + "," + n.y)).size).toBe(500);
});
