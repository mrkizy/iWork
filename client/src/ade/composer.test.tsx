import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import { expect, it, vi } from "vitest";
import { sample, display, click, task } from "./test-kit";

const vendorBox = () => screen.getByRole("combobox", { name: "输入框厂商" });
const modelBox = () => screen.getByRole("combobox", { name: "输入框模型" });
const choose = (field: HTMLElement, value: string) => fireEvent.change(field, { target: { value } });

it.each([true, false])("O-1：内容自适应可用=%s，长文本能伸缩，原生自适应时不强制量高", (supported) => {
  vi.stubGlobal("CSS", { ...window.CSS, supports: () => supported });
  try {
    display();
    const input = screen.getByLabelText("说出想法");
    const read = vi.fn(() => 520);
    Object.defineProperty(input, "scrollHeight", { get: read });
    fireEvent.input(input, { target: { value: "新行\n".repeat(20) } });
    expect(input.style.height).toBe(supported ? "" : "200px");
    read.mockReturnValue(73);
    fireEvent.input(input, { target: { value: "短句" } });
    expect(input.style.height).toBe(supported ? "" : "73px");
    expect(read).toHaveBeenCalledTimes(supported ? 0 : 2);
  } finally {
    vi.unstubAllGlobals();
  }
});

it("O-1 O-5 V-1 A-2 A-3：输入框就地选厂商和模型，保留附件、草稿与全局设置", async () => {
  const b = sample();
  b.settings.vendor = "claude";
  const { drop, call } = display(b);
  for (const box of [vendorBox(), modelBox()]) {
    expect(box).toHaveClass("iw-pill__text");
    expect(box.closest("label")).toHaveClass("iw-pill--model");
  }
  const input = screen.getByLabelText("说出想法");
  const text = " 逐字保留\n草稿 ";
  const file = { id: "f", name: "附件.txt", size: 3, mime: "text/plain", sha256: "abc" };
  fireEvent.input(input, { target: { value: text } });
  drop({ files: [file] });
  expect(within(vendorBox()).getByRole("option", { name: /Claude Code.*请先登录/ })).toBeDisabled();
  expect(modelBox()).toBeDisabled();
  expect(screen.getByRole("button", { name: "发送" })).toBeDisabled();
  choose(vendorBox(), "codex");
  choose(modelBox(), "actual");
  expect(input).toHaveValue(text);
  expect(screen.getByText("附件.txt")).toBeVisible();
  expect(call).not.toHaveBeenCalled();
  click("发送");
  await waitFor(() => expect(input).toHaveValue(""));
  expect(call).toHaveBeenLastCalledWith("command", "submit_idea", {
    text,
    files: [file],
    vendor: "codex",
    model: "actual",
  });
  click("任务树");
  click("总入口");
  expect(vendorBox()).toHaveValue("codex");
  expect(modelBox()).toHaveValue("actual");
  expect(b.settings.vendor).toBe("claude");
});

it("O-1 V-1：不可用时就地给出可选厂商，显式选择保留草稿，不代发或改默认", async () => {
  const b = sample();
  b.settings.vendor = "claude";
  const { call, drop, change } = display(b);
  const input = screen.getByLabelText("说出想法");
  const file = { id: "f", name: "附件.txt", size: 3, mime: "text/plain", sha256: "abc" };
  fireEvent.input(input, { target: { value: "未发的文字" } });
  drop({ files: [file] });
  const alternative = () => screen.queryByRole("button", { name: "使用 Codex" });
  expect(alternative()).toBeVisible();
  change("providers", "codex", { ...b.providers.codex, available: false, reason: "不可用" });
  expect(alternative()).toBeNull();
  change("providers", "codex", { ...b.providers.codex, available: true, reason: "" });
  expect(vendorBox()).toHaveValue("");
  alternative()!.focus();
  click("使用 Codex");
  await waitFor(() => expect(input).toHaveFocus());
  expect(vendorBox()).toHaveValue("codex");
  expect(input).toHaveValue("未发的文字");
  expect(screen.getByText("附件.txt")).toBeVisible();
  expect(b.settings.vendor).toBe("claude");
  expect(alternative()).toBeNull();
  expect(call).not.toHaveBeenCalled();
  click("发送");
  await waitFor(() =>
    expect(call).toHaveBeenCalledWith("command", "submit_idea", {
      text: "未发的文字",
      files: [file],
      vendor: "codex",
    }),
  );
});

it("R-7 O-5：选模型即指定其厂商，切换清空旧模型，恢复默认时不发多余参数", async () => {
  const b = sample();
  b.providers.claude = { ...b.providers.claude, available: true, reason: "", models: ["other"] };
  const { call } = display(b);
  const input = screen.getByLabelText("说出想法");
  for (const [model, extra] of [
    ["actual", { vendor: "codex", model: "actual" }],
    ["", { vendor: "claude" }],
    ["", {}],
  ] as const) {
    if (model) choose(modelBox(), model);
    else choose(vendorBox(), "vendor" in extra ? extra.vendor : "");
    expect(modelBox()).toHaveValue(model);
    const text = "这是想法";
    fireEvent.input(input, { target: { value: text } });
    fireEvent.keyDown(input, { key: "Enter" });
    await waitFor(() => expect(input).toHaveValue(""));
    expect(call).toHaveBeenLastCalledWith("command", "submit_idea", { text, files: [], ...extra });
  }
});

it("V-1：异步更新模型目录，失效选项不静默改发其他厂商或模型", async () => {
  const b = sample();
  b.providers.codex.models = [];
  const { change, call } = display(b);
  change("providers", "codex", { ...b.providers.codex, models: ["first", "next"] });
  choose(modelBox(), "next");
  fireEvent.input(screen.getByLabelText("说出想法"), { target: { value: "草稿" } });
  change("providers", "codex", { ...b.providers.codex, models: ["first"] });
  expect(screen.getByRole("button", { name: "发送" })).toBeDisabled();
  expect(modelBox()).toHaveValue("next");
  choose(modelBox(), "");
  expect(screen.getByRole("button", { name: "发送" })).toBeEnabled();
  change("providers", "codex", { ...b.providers.codex, available: false, reason: "已过期" });
  expect(screen.getByRole("button", { name: "发送" })).toBeDisabled();
  expect(call).not.toHaveBeenCalled();
});

it("V-4：已启动任务锁定厂商，从插话栏选择下回合模型，订阅生效且保留思考强度", async () => {
  const b = sample(1);
  const t = task(1, { effort: "low" });
  b.tasks.t1 = t;
  b.providers.codex.models.push("next");
  const { call, change } = display(b);
  click("任务树");
  click("测试任务1");
  const input = screen.getByLabelText("插话");
  fireEvent.input(input, { target: { value: "继续" } });
  expect(vendorBox()).toBeDisabled();
  choose(modelBox(), "next");
  await waitFor(() =>
    expect(call).toHaveBeenCalledWith("command", "set_model", {
      id: "t1",
      vendor: "codex",
      model: "next",
      effort: "low",
    }),
  );
  change("tasks", "t1", { ...t, model: "next" });
  expect(modelBox()).toHaveValue("next");
  expect(input).toHaveValue("继续");
});

it("V-4：未启动时可直接换厂商，清空不兼容的模型和思考强度，拒绝时回显原值", async () => {
  const b = sample(1);
  b.tasks.t1 = task(1, { status: "queued", session: "", vendor: "claude", model: "old", effort: "old" });
  const { call } = display(b);
  click("任务树");
  click("测试任务1");
  call.mockRejectedValueOnce(new Error("任务已启动"));
  choose(vendorBox(), "codex");
  expect(await screen.findByText(/任务已启动/)).toBeVisible();
  expect(vendorBox()).toHaveValue("claude");
  expect(call).toHaveBeenCalledWith("command", "set_model", {
    id: "t1",
    vendor: "codex",
    model: "",
    effort: "",
  });
});
