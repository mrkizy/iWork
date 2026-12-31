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
