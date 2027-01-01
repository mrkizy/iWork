import { fireEvent, screen, waitFor } from "@solidjs/testing-library";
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

it("AC33 A-2：单个模型拒收图片时，仅在对应消息显示文件路径提示", () => {
  const b = sample(1);
  const image = { ...file, name: "测站.png", mime: "image/png" };
  b.providers.codex.images = true;
  b.providers.codex.image_support_known = true;
  for (const id of ["a", "b"]) {
    b.ideas[id] = {
      id,
      vendor: "codex",
      original: { id, text: "看看测站 " + id, files: [image], role: "user", at: id === "a" ? 1 : 2 },
      task: "",
      reply: "保留原答复 " + id,
      candidates: [],
      receipt: null,
      dispatched: false,
      done: true,
      error: "",
    };
  }
  const { change, drop } = display(b);
  const hint = /所选模型不接收图片，本次仅提供图片的本机文件路径/;
  expect(screen.queryByText(hint)).toBeNull();
  change("ideas", "a", { ...b.ideas.a, images_by_path: true });
  drop({ files: [image] });
  expect(screen.getByText(hint).closest("article")).toHaveTextContent("保留原答复 a");
  expect(screen.queryByText(/Codex 不支持直接接收图片/)).toBeNull();
  expect(screen.getByText("保留原答复 b")).toBeVisible();
});

it("AC33 A-2：检测结果到达后按厂商提示图片路径，适用于总入口、插话和答复", async () => {
  const b = sample(1);
  b.providers.codex.images = false;
  b.letters.l1 = letter(1, "confirm", { question: "继续吗？" });
  const { drop, change, call } = display(b);
  const image = { ...file, name: "界面.png", mime: "image/png" };
  const hint = /Codex 不支持直接接收图片，图片将以本机文件路径提供/;
  drop({ files: [image] });
  expect(screen.queryByText(hint)).toBeNull();
  const reported = { ...b.providers.codex, image_support_known: true };
  change("providers", "codex", reported);
  expect(screen.getByText(hint)).toBeVisible();
  change("providers", "codex", { ...reported, images: true });
  expect(screen.queryByText(hint)).toBeNull();
  change("providers", "codex", reported);
  click("任务树");
  click("测试任务1");
  drop({ files: [image] });
  expect(screen.getByText(hint)).toBeVisible();
  click("发送");
  await waitFor(() =>
    expect(call).toHaveBeenCalledWith("command", "interrupt", {
      id: "t1",
      text: "",
      files: [image],
    }),
  );
  click(/收件箱/);
  drop({ files: [file] });
  expect(screen.queryByText(hint)).toBeNull();
  drop({ files: [image] });
  expect(screen.getByText(hint)).toBeVisible();
});

it("I-5：答复完成得较晚时，不能把正在填写的另一封信切走", async () => {
  const b = sample(3);
  for (let i = 1; i <= 3; i++) b.letters["l" + i] = letter(i, "confirm", { question: "版本" + i });
  const { call } = display(b);
  click(/收件箱/);
  let sent!: (result: unknown) => void;
  call.mockImplementationOnce(() => new Promise((resolve) => (sent = resolve)));
  click("同意");
  fireEvent.click(screen.getByRole("option", { name: /请决定3/ }));
  fireEvent.input(screen.getByLabelText("回复内容"), { target: { value: "保留这条" } });
  sent({ seq: 2, replayed: false });
  await Promise.resolve();
  await Promise.resolve();
  expect(screen.getByLabelText("回复内容")).toHaveValue("保留这条");
  expect(screen.getByText("版本3")).toBeVisible();
});

it("O-1 A-2：发送失败后原文与附件仍可见，可以调整后再次发送", async () => {
  const { call, drop } = display();
  call.mockRejectedValueOnce(new Error("已失去连接"));
  const text = "失败也不丢失";
  fireEvent.input(screen.getByLabelText("说出想法"), { target: { value: text } });
  drop({ files: [file] });
  click("发送");
  expect(await screen.findByText(/已失去连接/)).toBeVisible();
  click("任务树");
  click("总入口");
  expect(screen.getByLabelText("说出想法")).toHaveValue(text);
  expect(screen.getByText(file.name)).toBeVisible();
  click("发送");
  await waitFor(() => expect(screen.getByLabelText("说出想法")).toHaveValue(""));
  expect(call).toHaveBeenLastCalledWith("command", "submit_idea", { text, files: [file] });
});

it("O-1 O-8 T-13 A-2：切页与唤起保留未发送的想法，任务插话和附件按任务隔开", async () => {
  const { drop, focus, call } = display(sample(2));
  const write = (label: string, value: string) =>
    fireEvent.input(screen.getByLabelText(label), { target: { value } });
  write("说出想法", "总入口的话");
  drop({ files: [file] });
  click("任务树");
  click("测试任务2");
  expect(screen.getByLabelText("插话")).toHaveValue("");
  expect(screen.queryByText(file.name)).toBeNull();
  write("插话", "只给任务二");
  const other = { ...file, name: "插话.txt", id: "second" };
  drop({ files: [other] });
  focus();
  expect(screen.getByLabelText("说出想法")).toHaveValue("总入口的话");
  expect(screen.getByText(file.name)).toBeVisible();
  expect(screen.queryByText(other.name)).toBeNull();
  click("任务树");
  click(/测试任务1.*样例库/);
  click("测试任务1");
  expect(screen.getByLabelText("插话")).toHaveValue("");
  expect(screen.queryByText(other.name)).toBeNull();
  click("关闭详情");
  click(/测试任务2.*样例库/);
  click("测试任务2");
  expect(screen.getByLabelText("插话")).toHaveValue("只给任务二");
  expect(screen.getByText(other.name)).toBeVisible();
  click("发送");
  await waitFor(() => expect(screen.getByLabelText("插话")).toHaveValue(""));
  expect(call).toHaveBeenCalledWith("command", "interrupt", { id: "t2", text: "只给任务二", files: [other] });
  click("关闭详情");
  click("测试任务2");
  expect(screen.queryByText(other.name)).toBeNull();
  expect(screen.getByLabelText("插话")).toHaveValue("");
});

it("I-5 A-2：切信保留各自正在填写的答复、附件和选项，原信答完即释放", async () => {
  const b = sample(2);
  b.letters.l1 = letter(1, "choice", {
    options: [
      { name: "甲", effect: "第一项", cost: "低" },
      { name: "乙", effect: "第二项", cost: "高" },
    ],
  });
  b.letters.l2 = letter(2, "confirm", { question: "第二封" });
  const { drop, call, change } = display(b);
  click(/收件箱/);
  const field = () => screen.getByLabelText("回复内容");
  fireEvent.keyDown(document.body, { key: "2" });
  fireEvent.input(field(), { target: { value: "只给一" } });
  drop({ files: [file] });
  fireEvent.keyDown(document.body, { key: "ArrowDown" });
  expect(field()).toHaveValue("");
  expect(screen.queryByText(file.name)).toBeNull();
  fireEvent.input(field(), { target: { value: "只给二" } });
  fireEvent.keyDown(document.body, { key: "ArrowUp" });
  expect(field()).toHaveValue("只给一");
  expect(screen.getByText(file.name)).toBeVisible();
  fireEvent.keyDown(field(), { key: "Enter", ctrlKey: true });
  await waitFor(() =>
    expect(call).toHaveBeenCalledWith("command", "reply", {
      id: "l1",
      answer: { action: "", text: "只给一", selected: [1], fields: null },
      files: [file],
    }),
  );
  change("letters", "l1", { ...b.letters.l1, state: "answered" });
  expect(field()).toHaveValue("只给二");
  change("letters", "l1", b.letters.l1);
  fireEvent.click(screen.getByRole("option", { name: /请决定1/ }));
  expect(field()).toHaveValue("");
  expect(screen.queryByText(file.name)).toBeNull();
});

it("A-2 O-1：附件选择或发送迟到时不跨页串用，正在发送的内容不能重发", async () => {
  const { call, drop } = display(sample(1));
  let finishPick!: (files: (typeof file)[]) => void;
  call.mockImplementationOnce(() => new Promise((resolve) => (finishPick = resolve)));
  click("添加附件");
  click("任务树");
  click("测试任务1");
  finishPick([file]);
  await Promise.resolve();
  expect(screen.queryByText(file.name)).toBeNull();
  click("总入口");
  expect(await screen.findByText(file.name)).toBeVisible();
  let sent!: (value: unknown) => void;
  call.mockImplementationOnce(() => new Promise((resolve) => (sent = resolve)));
  fireEvent.input(screen.getByLabelText("说出想法"), { target: { value: "发送一次" } });
  click("发送");
  click("设置");
  click("总入口");
  expect(screen.getByRole("button", { name: "发送" })).toBeDisabled();
  drop({ files: [{ ...file, id: "extra", name: "下一条.txt" }] });
  sent({ seq: 1, replayed: false });
  await waitFor(() => expect(screen.getByLabelText("说出想法")).toHaveValue(""));
  expect(screen.queryByText(file.name)).toBeNull();
  expect(screen.getByText("下一条.txt")).toBeVisible();
});

it("O-1 A-2 T-13：桌面拖入时即等待，切换任务再返回不会把文件带到错误位置", async () => {
  const { drop, call } = display(sample(1));
  let resolve!: (files: (typeof file)[]) => void;
  const incoming = new Promise<(typeof file)[]>((done) => {
    resolve = done;
  });
  fireEvent.input(screen.getByLabelText("说出想法"), { target: { value: "给总入口" } });
  drop({ incoming });
  expect(screen.getByRole("button", { name: "发送" })).toBeDisabled();
  expect(screen.getByText("正在添加")).toBeVisible();
  click("任务树");
  click("测试任务1");
  resolve([file]);
  await incoming;
  expect(screen.queryByText(file.name)).toBeNull();
  expect(screen.queryByText("正在添加")).toBeNull();
  click("总入口");
  expect(await screen.findByText(file.name)).toBeVisible();
  click("发送");
  await waitFor(() =>
    expect(call).toHaveBeenCalledWith("command", "submit_idea", { text: "给总入口", files: [file] }),
  );
});

it("I-5 A-2：导入中的附件随原信，不能转到下一封信或漏发", async () => {
  const b = sample(2);
  for (let i = 1; i <= 2; i++) b.letters["l" + i] = letter(i, "confirm", { question: "第" + i + "封" });
  const { drop, call } = display(b);
  click(/收件箱/);
  let finish!: (files: (typeof file)[]) => void;
  const incoming = new Promise<(typeof file)[]>((done) => {
    finish = done;
  });
  drop({ incoming });
  fireEvent.keyDown(document.body, { key: "Enter", ctrlKey: true });
  expect(call).not.toHaveBeenCalledWith("command", "reply", expect.anything());
  fireEvent.keyDown(document.body, { key: "ArrowDown" });
  finish([file]);
  await incoming;
  expect(screen.queryByText(file.name)).toBeNull();
  fireEvent.keyDown(document.body, { key: "ArrowUp" });
  expect(await screen.findByText(file.name)).toBeVisible();
});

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
  const platform = vi.spyOn(navigator, "platform", "get").mockReturnValue("Linux aarch64");
  try {
    fireEvent.paste(input, { clipboardData: { types: [], files: [] } });
    expect(call).not.toHaveBeenCalled();
  } finally {
    platform.mockRestore();
  }
});
