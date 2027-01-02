import { fireEvent, screen, within } from "@solidjs/testing-library";
import { expect, it } from "vitest";
import { click, display, letter, sample } from "./test-kit";

function large() {
  const board = sample(2);
  for (let n = 1; n <= 428; n++)
    board.letters["l" + n] = { ...letter(n, n === 400 ? "choice" : "confirm"), task: n === 388 ? "t2" : "t1" };
  const view = display(board);
  click(/收件箱/);
  const list = screen.getByRole("listbox", { name: "信件列表" });
  Object.defineProperty(list, "clientHeight", { value: 600 });
  const buttons = () => within(list).getAllByRole("option");
  const selected = () => within(list).getByRole("option", { selected: true });
  return { board, view, list, buttons, selected };
}

it("I-1 I-7 AC19：428 封待办只挂载视口附近的行，滚到底仍能打开最后一封", () => {
  const { list, buttons, selected } = large();
  expect(buttons().length).toBeLessThan(60);
  expect(selected()).toHaveAttribute("aria-setsize", "428");
  expect(selected()).toHaveAttribute("aria-posinset", "1");
  fireEvent.scroll(list, { target: { scrollTop: 1_000_000 } });
  const end = buttons().at(-1)!;
  expect(end).toHaveAttribute("aria-posinset", "428");
  expect(end).toHaveTextContent("请决定428");
  expect(end).toHaveAttribute("aria-selected", "false");
  fireEvent.click(end);
  expect(selected()).toBe(end);
  expect(buttons().length).toBeLessThan(60);
  fireEvent.change(screen.getByLabelText("按类型筛选"), { target: { value: "choice" } });
  expect(buttons()).toHaveLength(1);
  expect(selected()).toHaveTextContent("请决定400");
  expect(list.scrollTop).toBe(0);
  fireEvent.change(screen.getByLabelText("按类型筛选"), { target: { value: "review" } });
  expect(within(list).getByText("没有符合条件的信件")).toBeInTheDocument();
});

it("I-8 I-10：从末行连续向前切换，跨视口后焦点、选中和任务跳转保留行号", async () => {
  const { list, buttons, selected, view } = large();
  fireEvent.scroll(list, { target: { scrollTop: 1_000_000 } });
  const end = buttons().at(-1)!;
  end.focus();
  fireEvent.click(end);
  for (let n = 0; n < 40; n++) fireEvent.keyDown(document.activeElement!, { key: "ArrowUp" });
  await Promise.resolve();
  expect(selected()).toHaveTextContent("请决定388");
  expect(selected()).toHaveFocus();
  expect(buttons().length).toBeLessThan(60);
  view.change("letters", "l1");
  expect(selected()).toHaveAttribute("aria-posinset", "387");
  expect(selected()).toHaveAttribute("aria-setsize", "427");
  click("测试任务2");
  click(/信件 1/);
  click(/请决定388/);
  const reopened = within(screen.getByRole("listbox", { name: "信件列表" }));
  expect(reopened.getByRole("option", { selected: true })).toHaveTextContent("请决定388");
});

it("I-1 I-7 I-10：后台来信不把正在查看的列表拉回开头，键盘换信才重新定位", () => {
  const { list, buttons, selected, view } = large();
  fireEvent.scroll(list, { target: { scrollTop: 20000 } });
  const before = buttons()[0];
  expect(Number(before.getAttribute("aria-posinset"))).toBeGreaterThan(100);
  view.change("letters", "l429", letter(429, "confirm"));
  expect(before).toBe(buttons()[0]);
  expect(before).toHaveAttribute("aria-setsize", "429");
  expect(list.scrollTop).toBe(20000);
  fireEvent.keyDown(document.body, { key: "j" });
  expect(selected()).toHaveAttribute("aria-posinset", "2");
  expect(list.scrollTop).toBeLessThan(600);
  expect(document.body).toHaveFocus();
});

it("I-7 I-10：列表从紧凑布局进入长列表再返回，选中项和末尾边界稳定", () => {
  const b = sample(1);
  for (let i = 1; i <= 64; i++) b.letters["l" + i] = letter(i, "confirm");
  const { change } = display(b);
  click(/收件箱/);
  const list = screen.getByRole("listbox", { name: "信件列表" });
  const rows = () => within(list).getAllByRole("option");
  const active = () => within(list).getByRole("option", { selected: true });
  expect(rows()).toHaveLength(64);
  fireEvent.click(rows()[63]);
  change("letters", "l65", letter(65, "confirm"));
  expect(rows().length).toBeLessThan(60);
  expect(active()).toHaveAttribute("aria-posinset", "64");
  fireEvent.keyDown(document.body, { key: "ArrowDown" });
  fireEvent.keyDown(document.body, { key: "ArrowDown" });
  expect(active()).toHaveAttribute("aria-posinset", "65");
  change("letters", "l1");
  expect(rows()).toHaveLength(64);
  expect(active()).toHaveAttribute("aria-posinset", "64");
  expect(active()).toHaveTextContent("请决定65");
});
