import { fireEvent, screen } from "@solidjs/testing-library";
import { expect, it, vi } from "vitest";
import { click, display, letter, sample } from "./test-kit";

const file = {
  id: "f",
  name: "附件.txt",
  size: 3,
  mime: "text/plain",
  sha256: "abc",
};
const advise = "请在总入口、回复或插话输入框添加附件。";

it("A-2：在设置页拖入文件不覆盖草稿，也不会自动夹带到下一封答复", () => {
  const b = sample();
  b.letters.l1 = letter(1, "confirm", { question: "确认吗？" });
  const { drop } = display(b);
  click("设置");
  fireEvent.input(screen.getByLabelText("追加提示词"), {
    target: { value: "测试草稿" },
  });
  drop({ files: [file] });
  expect(screen.getByLabelText("追加提示词")).toHaveValue("测试草稿");
  expect(screen.getByText(advise)).toBeInTheDocument();
  click(/收件箱/);
  expect(screen.getByLabelText("回复内容")).toBeInTheDocument();
  expect(screen.queryByText(file.name)).not.toBeInTheDocument();
  drop({ files: [file] });
  expect(screen.getAllByText(file.name)).toHaveLength(1);
});

it("O-1 A-2：拖入无输入框的页面回到总入口，有对话框时不附到背后", () => {
  const { drop } = display();
  click("任务树");
  click("新建任务");
  drop({ files: [file] });
  expect(screen.getByRole("dialog")).toBeInTheDocument();
  expect(screen.getByText(advise)).toBeInTheDocument();
  click("取消");
  drop({ files: [file] });
  expect(screen.getByLabelText("说出想法")).toBeInTheDocument();
  expect(screen.getAllByText(file.name)).toHaveLength(1);
});

it("A-2：任务插话接收拖放，脚本生成的空粘贴不会触发系统读取", () => {
  const { drop, call } = display();
  click("任务树");
  click("测试任务10");
  const input = screen.getByLabelText("插话");
  drop({ files: [file] });
  expect(screen.getByText(file.name)).toBeInTheDocument();
  call.mockClear();
  const platform = vi
    .spyOn(navigator, "platform", "get")
    .mockReturnValue("Linux aarch64");
  try {
    fireEvent.paste(input, { clipboardData: { types: [], files: [] } });
    expect(call).not.toHaveBeenCalled();
  } finally {
    platform.mockRestore();
  }
});
