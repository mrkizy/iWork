import { For, Show, createMemo } from "solid-js";
import { Icon } from "../ui/Icon";
import { useView } from "./controller";
import { vendorLocked, type Task } from "./model";

type Choice = { vendor: string; model: string };

export function useComposerRuntime(task: () => Task | undefined) {
  const v = useView();
  const choice = (): Choice => task() ?? v.ideaChoice();
  const vendor = () => choice().vendor || v.board.settings.vendor;
  const provider = () => v.board.providers[vendor()];
  const models = createMemo(() => [...new Set(provider()?.models ?? [])]);
  const outdated = () => !!choice().model && !models().includes(choice().model);
  const issue = () => {
    if (!provider()?.available) return provider()?.reason || "正在检测厂商";
    if (outdated()) return "所选模型已不在厂商列表中，请重新选择";
    return "";
  };

  async function select(next: Choice) {
    const current = task();
    if (!current) {
      v.chooseIdea(next);
      return;
    }
    await v.act(
      "set_model",
      { id: current.id, ...next, effort: next.vendor === current.vendor ? current.effort : "" },
      "下个回合使用新的设置",
    );
  }

  return { task, choice, vendor, provider, models, outdated, issue, select };
}

export function ComposerRuntime(p: {
  runtime: ReturnType<typeof useComposerRuntime>;
  disabled: boolean;
  saving: (value: boolean) => void;
}) {
  const v = useView();
  const r = p.runtime;
  const locked = () => {
    const task = r.task();
    return task && vendorLocked(task);
  };
  async function update(el: HTMLSelectElement, field: keyof Choice) {
    const value = el.value;
    if (p.disabled || value === r.choice()[field]) return;
    const next = field === "vendor" ? { vendor: value, model: "" } : { vendor: r.vendor(), model: value };
    const task = r.task();
    if (task) {
      // 任务变更以订阅回显为准，避免在命令被拒绝时短暂显示错误的值。
      el.value = task[field];
      p.saving(true);
    }
    try {
      await r.select(next);
    } finally {
      if (task) p.saving(false);
    }
  }
  const defaultProvider = () => v.board.providers[v.board.settings.vendor];
  const vendorHint = () =>
    locked()
      ? "任务开始后已绑定 " + v.providerName(r.vendor())
      : r.task()
        ? "选择任务厂商"
        : "用于总入口和分派的新任务。追加到已有任务时沿用该任务的选择。";
  return (
    <div class="runtime-options">
      <label class="iw-pill--model" title={vendorHint()}>
        <select
          class="iw-pill__text"
          aria-label="输入框厂商"
          value={r.choice().vendor}
          disabled={p.disabled || locked()}
          onChange={(e) => void update(e.currentTarget, "vendor")}
        >
          <Show when={!r.task()}>
            <option value="" selected={!r.choice().vendor} disabled={!defaultProvider()?.available}>
              {defaultProvider()?.available ? "默认 · " + defaultProvider().name : "选择厂商"}
            </option>
          </Show>
          <Show when={r.choice().vendor && !r.provider()}>
            <option disabled selected value={r.choice().vendor}>
              {r.choice().vendor} · 未检测到
            </option>
          </Show>
          <For each={Object.values(v.board.providers)}>
            {(provider) => (
              <option
                value={provider.id}
                selected={r.choice().vendor === provider.id}
                disabled={!provider.available}
              >
                {provider.name}
                {provider.available ? "" : " · " + provider.reason}
              </option>
            )}
          </For>
        </select>
        <Show when={!locked()}>
          <Icon name="chevronDown" size={13} />
        </Show>
      </label>
      <label class="iw-pill--model" title={r.choice().model || (r.task() ? "下个回合生效" : "选择模型")}>
        <select
          class="iw-pill__text"
          aria-label="输入框模型"
          value={r.choice().model}
          disabled={p.disabled || !r.provider()?.available || (!r.models().length && !r.choice().model)}
          onChange={(e) => void update(e.currentTarget, "model")}
        >
          <option value="" selected={!r.choice().model}>
            模型 · 跟随厂商
          </option>
          <Show when={r.outdated()}>
            <option disabled selected value={r.choice().model}>
              {r.choice().model} · 不可用
            </option>
          </Show>
          <For each={r.models()}>
            {(model) => (
              <option value={model} selected={model === r.choice().model}>
                {model}
              </option>
            )}
          </For>
        </select>
        <Icon name="chevronDown" size={13} />
      </label>
    </div>
  );
}
