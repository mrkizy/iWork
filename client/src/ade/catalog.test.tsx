import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import { expect, it } from "vitest";
import { click, display, sample } from "./test-kit";

const selector = () => screen.getByRole<HTMLSelectElement>("combobox", { name: "输入框模型" });
const list = () => Array.from(selector().options, (o) => [o.value, o.disabled]);

it("A-3 R-7：可选值和名称取自厂商，显示别名的版本，发送原始值", async () => {
  const b = sample();
  const source = {
    ...b.providers.codex,
    models: ["Shore.X", "shore.x", "default"],
    model_names: { "Shore.X": "潮汐 3.8", default: "自动选择" },
  };
  const { change, call } = display(b);
  change("providers", "codex", source);
  expect(list()).toEqual([
    ["", false],
    ["Shore.X", false],
    ["shore.x", false],
    ["default", false],
  ]);
  expect(within(selector()).getByRole("option", { name: /潮汐 3.8/ })).toHaveValue("Shore.X");
  expect(within(selector()).getByRole("option", { name: /自动选择/ })).toHaveValue("default");
  fireEvent.change(selector(), { target: { value: "Shore.X" } });
  const box = screen.getByLabelText("说出想法");
  fireEvent.input(box, { target: { value: "列出正在执行的任务" } });
  fireEvent.keyDown(box, { key: "Enter" });
  await waitFor(() =>
    expect(call).toHaveBeenLastCalledWith("command", "submit_idea", {
      text: "列出正在执行的任务",
      vendor: "codex",
      model: "Shore.X",
      files: [],
    }),
  );
  change("providers", "codex", { ...source, model_names: { "Shore.X": "潮汐 4.1" } });
  expect(selector()).toHaveValue("Shore.X");
  expect(within(selector()).queryByText(/潮汐 3.8/)).toBeNull();
  expect(within(selector()).getByText(/潮汐 4.1/)).toBeInTheDocument();
});

it("A-3 V-1：重新检测不冒用上一次的列表，失败后在输入框重试，未指定模型仍可发送", async () => {
  const b = sample();
  const { change, call } = display(b);
  const p = { ...b.providers.codex, models: [] };
  change("providers", "codex", { ...p, catalog_status: "loading" });
  expect(selector()).toBeDisabled();
  expect(selector()).toHaveTextContent("正在获取模型");
  const box = screen.getByLabelText("说出想法");
  fireEvent.input(box, { target: { value: "草稿" } });
  change("providers", "codex", { ...p, catalog_status: "failed" });
  expect(screen.getByText(/未能获取模型列表/)).toBeVisible();
  expect(screen.getByRole("button", { name: "发送" })).toBeEnabled();
  click("重新检测");
  await waitFor(() => expect(call).toHaveBeenCalledWith("command", "detect", {}));
  change("providers", "codex", { ...p, catalog_status: "empty" });
  expect(screen.getByText(/未返回可选模型/)).toBeVisible();
  change("providers", "codex", { ...p, models: ["provider/9"] });
  expect(list()).toEqual([
    ["", false],
    ["provider/9", false],
  ]);
  expect(box).toHaveValue("草稿");
  expect(screen.queryByText(/未返回可选模型/)).toBeNull();
});

it("V-4：任务输入框不把消失的选项偷偷换成默认值", () => {
  const b = sample(1);
  b.tasks.t1.model = "actual";
  const { change, call } = display(b);
  click("任务树");
  click("测试任务1");
  const box = screen.getByLabelText("插话");
  fireEvent.input(box, { target: { value: "改完再提交" } });
  change("providers", "codex", { ...b.providers.codex, models: ["future"] });
  expect(list()).toContainEqual(["actual", true]);
  expect(selector()).toHaveValue("actual");
  expect(screen.getByText(/所选模型已不在厂商列表/)).toBeVisible();
  fireEvent.keyDown(box, { key: "Enter" });
  expect(box).toHaveValue("改完再提交");
  expect(call).not.toHaveBeenCalledWith("command", "interrupt", expect.anything());
});

it("A-3：设置和项目复用同一份返回值，检测完成前不按计时器恢复按钮", () => {
  const b = sample();
  b.projects.p.model = "retired";
  const { change } = display(b);
  click("设置");
  const provider = { ...b.providers.codex, models: [] };
  change("providers", "codex", { ...provider, catalog_status: "loading" });
  expect(screen.getByRole("button", { name: "检测中…" })).toBeDisabled();
  change("providers", "codex", {
    ...provider,
    models: ["provider/7", "Beta"],
    model_names: { "provider/7": "正式版" },
  });
  expect(screen.getByRole("button", { name: "重新检测" })).toBeEnabled();
  expect(screen.getByText(/正式版 · provider\/7 Beta/)).toBeInTheDocument();
  click("编辑");
  const select = screen.getByRole<HTMLSelectElement>("combobox", { name: "模型" });
  expect(select).toHaveValue("retired");
  expect(Array.from(select.options, (o) => [o.value, o.disabled])).toEqual([
    ["", false],
    ["retired", true],
    ["provider/7", false],
    ["Beta", false],
  ]);
  expect(within(select).getByText(/正式版/)).toHaveValue("provider/7");
  fireEvent.change(select, { target: { value: "" } });
  expect(select).toHaveValue("");
  expect(within(select).queryByText(/retired/)).toBeNull();
});

it("V-4：两家可重名，切换时名称、原始值与加载状态都只取当前厂商", () => {
  const b = sample();
  const { change } = display(b);
  const vendor = screen.getByRole("combobox", { name: "输入框厂商" });
  const alias = "shared";
  for (const code of ["codex", "claude"]) {
    change("providers", code, {
      ...b.providers[code],
      available: true,
      reason: "",
      models: [alias],
      model_names: { shared: "name-" + code },
    });
  }
  fireEvent.change(selector(), { target: { value: alias } });
  expect(selector()).toHaveTextContent("name-codex");
  fireEvent.change(vendor, { target: { value: "claude" } });
  expect(selector()).toHaveValue("");
  expect(selector()).toHaveTextContent("name-claude");
  expect(selector()).not.toHaveTextContent("name-codex");
  fireEvent.change(selector(), { target: { value: alias } });
  change("providers", "codex", { ...b.providers.codex, catalog_status: "failed", models: [] });
  expect(screen.queryByText(/未能获取模型列表/)).toBeNull();
  expect(selector()).toHaveValue(alias);
});
