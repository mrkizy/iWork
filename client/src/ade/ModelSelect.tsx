import { For, Show, createEffect } from "solid-js";
import type { Provider } from "./model";

export function modelLabel(p: Provider | undefined, id: string) {
  const name = p?.model_names?.[id];
  return typeof name === "string" && name.trim() && name !== id ? name + " · " + id : id;
}

export function catalogNotice(p?: Provider) {
  if (!p?.available) return "";
  if (p.catalog_status === "failed") return "未能获取模型列表，可跟随厂商或重新检测";
  if (p.catalog_status === "empty") return "厂商未返回可选模型，可跟随厂商或重新检测";
  return "";
}

export function modelMissing(provider: Provider | undefined, id: string) {
  return !!id && !provider?.models.includes(id);
}

export function ModelSelect(p: {
  provider?: Provider;
  inherited?: string;
  value: string;
  compact?: boolean;
  disabled?: boolean;
  onChange: (el: HTMLSelectElement) => void;
}) {
  const models = () => p.provider?.models ?? [];
  const loading = () => p.provider?.catalog_status === "loading";
  function defaultText() {
    if (p.inherited) return "项目默认 · " + modelLabel(p.provider, p.inherited);
    if (loading() && !p.value) return "正在获取模型…";
    return p.compact ? "模型 · 跟随厂商" : "跟随厂商";
  }
  let select!: HTMLSelectElement;
  // 浏览器删掉原选项时会把选中值改成第一项。即使整个列表被替换，也要回显原选择。
  createEffect(() => {
    models();
    select.value = p.value;
  });
  return (
    <select
      ref={select}
      class={p.compact ? "iw-pill__text" : "iw-select"}
      aria-label={p.compact ? "输入框模型" : "模型"}
      disabled={p.disabled || ((!p.provider?.available || !models().length) && !p.value)}
      onChange={(e) => p.onChange(e.currentTarget)}
    >
      <option value="" selected={!p.value}>
        {defaultText()}
      </option>
      <Show when={modelMissing(p.provider, p.value)}>
        <option disabled selected value={p.value}>
          {p.value} · {loading() ? "检测中" : "不可用"}
        </option>
      </Show>
      <For each={models()}>
        {(id) => (
          <option value={id} selected={id === p.value}>
            {modelLabel(p.provider, id)}
          </option>
        )}
      </For>
    </select>
  );
}
