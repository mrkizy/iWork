import { fireEvent, screen, waitFor } from "@solidjs/testing-library";
import { expect, it, vi } from "vitest";
import { display, sample, letter, click } from "./test-kit";

const file = { id: "d1", name: "patch.diff", sha256: "first", size: 37112, mime: "text/plain" };
const bytes = (s: string) => new TextEncoder().encode(s);

function review() {
  const b = sample(1);
  b.letters.l1 = letter(1, "review", {
    diff: file,
    conclusion: "完成修正",
    checks: "ok",
    verify: "核对文件",
    remaining: "无",
  });
  const result = display(b);
  click(/收件箱/);
  return result;
}

it("I-9 T-13：展开大型差异，窗口外用占位高度，末行仍可读取", async () => {
  const { io, view } = review();
  const count = 100000;
  io.file = async () =>
    bytes(Array.from({ length: count }, (_, i) => (i % 2 ? "-" : "+") + "line " + i).join("\n"));
  click("查看完整差异");
  await screen.findByText("+line 0");
  const box = view.container.querySelector(".diff") as HTMLElement;
  expect(box.querySelectorAll("span").length).toBeLessThan(80);
  expect(box.querySelector(".added")).toHaveTextContent("+line 0");
  expect(box.querySelector(".deleted")).toHaveTextContent("-line 1");
  box.scrollTop = count * 20 - 320;
  fireEvent.scroll(box);
  await screen.findByText("-line " + (count - 1));
  expect(box.querySelectorAll("span").length).toBeLessThan(80);
  expect(screen.queryByText("+line 0")).not.toBeInTheDocument();
});

it("I-9：同一封信的差异更新时，忽略上次文件读取的迟到结果", async () => {
  const { io, change } = review();
  let finish!: (data: Uint8Array) => void;
  const higher = { ...file, id: "d2", sha256: "second" };
  io.file = vi
    .fn()
    .mockReturnValueOnce(
      new Promise<Uint8Array>((r) => {
        finish = r;
      }),
    )
    .mockResolvedValueOnce(bytes("+second"));
  click("查看完整差异");
  change("letters", "l1", letter(1, "review", { diff: higher }));
  finish(bytes("-first"));
  await waitFor(() => expect(screen.getByRole("button", { name: "查看完整差异" })).not.toBeDisabled());
  click("查看完整差异");
  await screen.findByText("+second");
  expect(io.file).toHaveBeenCalledWith(higher);
  expect(screen.queryByText("-first")).not.toBeInTheDocument();
});

it("I-9：文件不可读时显示原因，重试成功时旧错误消失", async () => {
  const { io } = review();
  io.file = vi.fn().mockRejectedValueOnce(Error("文件读取失败")).mockResolvedValueOnce(bytes("+change"));
  click("查看完整差异");
  await screen.findByText(/文件读取失败/);
  click("收起差异");
  click("查看完整差异");
  await screen.findByText("+change");
  expect(screen.queryByText(/文件读取失败/)).not.toBeInTheDocument();
});

it("T-13：保留检查期间收到插话的交付，说明原因和再次提交的状态", () => {
  const b = sample(1);
  b.deliveries.prev = {
    id: "prev",
    task: "t1",
    number: 1,
    created: 1,
    outcome: "superseded",
    conclusion: "已列出八项",
    checks: "运行通过",
    verify: "命令检查",
    revision: "",
    remaining: "无",
    changes: "无",
    files: [],
    diff: null,
  };
  b.deliveries.next = {
    ...b.deliveries.prev,
    id: "next",
    number: 2,
    created: 2,
    outcome: "review",
    conclusion: "补充以后有九项",
  };
  display(b);
  click("任务树");
  click("测试任务1");
  click("交付");
  expect(screen.getByText("有新消息，本次交付已保留")).toBeInTheDocument();
  expect(screen.getByText("等待验收")).toBeInTheDocument();
  expect(screen.getByText("已列出八项")).toBeInTheDocument();
  expect(screen.getByText("补充以后有九项")).toBeInTheDocument();
});

it("T-13 I-3：尚在运行的回合中断不会被标成检查中断", () => {
  const b = sample(1);
  b.deliveries.draft = {
    id: "draft",
    task: "t1",
    number: 1,
    created: 1,
    outcome: "interrupted",
    conclusion: "提交了初稿",
    checks: "",
    verify: "比对原文",
    revision: "",
    remaining: "无",
    changes: "",
    files: [],
    diff: null,
  };
  display(b);
  click("任务树");
  click("测试任务1");
  click("交付");
  expect(screen.getByText("提交了初稿")).toBeInTheDocument();
  expect(screen.queryByText("检查中断")).not.toBeInTheDocument();
  expect(screen.getByText("回合中断，尚未开始检查")).toBeInTheDocument();
});

it("I-9 T-13 验收信和交付历史可独立保存检查日志，不混在截图里", async () => {
  const b = sample(1);
  const log = { ...file, name: "checks.log" };
  const d = {
    id: "d",
    task: "t1",
    number: 1,
    created: 1,
    outcome: "review",
    conclusion: "测试已通过",
    checks: "完整输出见检查记录",
    check_log: log,
    verify: "运行检查",
    revision: "",
    remaining: "无",
    changes: "",
    files: [],
    diff: null,
  };
  b.deliveries.d = d;
  b.letters.l1 = letter(1, "review", d);
  const { call, io } = display(b);
  io.file = vi.fn();
  click(/收件箱/);
  const save = async (count: number) => {
    fireEvent.click(screen.getByTitle("另存为 checks.log"));
    await waitFor(() =>
      expect(call).toHaveBeenNthCalledWith(count, "save", "file", {
        name: "checks.log",
        keyword: JSON.stringify(log),
      }),
    );
    expect(io.file).not.toHaveBeenCalled();
  };
  await save(1);
  click("任务树");
  click("测试任务1");
  click("交付");
  await save(2);
});

it("I-9 T-13：验证方法保留 Python 下标、实参、缩进和 HTML 字面量", () => {
  const b = sample(1);
  const verify = "assert [ns['boxes'](n) for n in [1, 2]]\n  print('<input>')";
  b.letters.l1 = letter(1, "review", { verify, conclusion: "**重要**" });
  const { view } = display(b);
  click(/收件箱/);
  const method = screen.getByRole("heading", { name: "验证方法" }).nextElementSibling!;
  expect(method.textContent).toBe(verify);
  expect(method.childElementCount).toBe(0);
  expect(view.container.querySelector(".evidence strong")?.textContent).toBe("重要");
});
