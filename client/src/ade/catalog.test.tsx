import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import { expect, it } from "vitest";
import { click, display, sample } from "./test-kit";

const selector = () => screen.getByRole<HTMLSelectElement>("combobox", { name: "输入框模型" });
const list = () => Array.from(selector().options, (o) => [o.value, o.disabled]);

function twoCatalogs() {
  const b = sample();
  Object.assign(b.providers.claude, { available: true, reason: "", models: ["actual", "another"] });
  Object.assign(b.projects.p, { vendor: "", model_vendor: "codex", model: "actual", effort: "low" });
  return b;
}

it("A-3 R-7：新任务标明项目默认值，另一家同名的模型和强度不沿用", () => {
  const b = twoCatalogs();
  display(b);
  click("任务树");
  click("新建任务");
  const form = within(screen.getByRole("dialog"));
  fireEvent.click(form.getByText("模型、思考强度"));
  const field = (name: string) => form.getByRole<HTMLSelectElement>("combobox", { name });
  const option = (name: string) => field(name).selectedOptions[0].textContent;
  expect(option("模型")).toBe("项目默认 · actual");
  expect(option("思考强度")).toBe("项目默认 · low");
  fireEvent.change(field("厂商"), { target: { value: "claude" } });
  expect(option("模型")).toBe("跟随厂商");
  expect(option("思考强度")).toBe("跟随厂商");
  fireEvent.change(field("厂商"), { target: { value: "codex" } });
  expect(option("模型")).toBe("项目默认 · actual");
});

it.each([
  ["模型", "actual"],
  ["思考强度", "low"],
])("A-3 V-4：手动任务明确指定%s后切全局不串用", (name, value) => {
  const b = twoCatalogs();
  const { change } = display(b);
  click("任务树");
  click("新建任务");
  const form = within(screen.getByRole("dialog"));
  fireEvent.click(form.getByText("模型、思考强度"));
  const field = (name: string) => form.getByRole<HTMLSelectElement>("combobox", { name });
  fireEvent.change(field(name), { target: { value } });
  change("settings", "global", { ...b.settings, vendor: "claude" });
  expect(field("厂商")).toHaveValue("codex");
  expect(field(name)).toHaveValue(value);
});

it.each([false, true])("A-3：跟随全局后仅保留原厂商设置，改选新模型 %s", async (replace) => {
  const b = twoCatalogs();
  b.settings.vendor = "claude";
  const { call } = display(b);
  click("设置");
  expect(screen.getByText("仅 Codex 使用 · actual · low")).toBeVisible();
  click("编辑");
  const form = within(screen.getByRole("dialog"));
  expect(form.getByText(/已为 Codex 保留/)).toBeVisible();
  const model = form.getByRole<HTMLSelectElement>("combobox", { name: "模型" });
  expect(model).toHaveValue("");
  expect(form.getByRole("combobox", { name: "思考强度" })).toHaveValue("");
  if (replace) fireEvent.change(model, { target: { value: "actual" } });
  fireEvent.click(form.getByRole("button", { name: "保存" }));
  await waitFor(() =>
    expect(call).toHaveBeenCalledWith(
      "command",
      "project_settings",
      expect.objectContaining({
        vendor: "",
        model_vendor: replace ? "claude" : "codex",
        model: "actual",
        effort: replace ? "" : "low",
      }),
    ),
  );
});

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
