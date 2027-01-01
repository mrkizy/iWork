import {
  For,
  Show,
  createEffect,
  createMemo,
  createResource,
  createSignal,
  onCleanup,
  onMount,
  untrack,
  type JSX,
} from "solid-js";
import { Button, IconButton } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { Markdown } from "../ui/Markdown";
import { useView } from "./controller";
import { ModelSelect } from "./ModelSelect";
import { ComposerRuntime, useComposerRuntime } from "./ComposerRuntime";
import type { Input } from "./inputs";
import {
  formatSize,
  roleNames,
  shortcutLabel,
  taskLabel,
  time,
  visibleStatus,
  type FileRef,
  type Message,
  type Task,
} from "./model";
import "../composer/Composer.css";

export function Title(props: { title: string; detail?: string; children?: JSX.Element }) {
  return (
    <header class="top">
      <h1>{props.title}</h1>
      <Show when={props.detail}>
        <span class="sub clipped">{props.detail}</span>
      </Show>
      <span class="space" />
      {props.children}
    </header>
  );
}
export function Field(props: { name: string; hint?: string; children: JSX.Element }) {
  return (
    <label class="iw-field">
      <span class="iw-field__label">{props.name}</span>
      {props.children}
      <Show when={props.hint}>
        <span class="iw-field__hint">{props.hint}</span>
      </Show>
    </label>
  );
}
export function Empty(props: { title: string; children?: JSX.Element }) {
  return (
    <div class="empty">
      <strong>{props.title}</strong>
      <div>{props.children}</div>
    </div>
  );
}
export function StatusPill(props: { task: Task }) {
  const v = useView();
  const status = () => visibleStatus(props.task, v.board.letters);
  return (
    <span class="status" data-state={status()}>
      <i />
      {taskLabel(props.task, status())}
    </span>
  );
}
export function Rich(props: { text?: string }) {
  const v = useView();
  return (
    <Show when={props.text}>
      <Markdown class="iw-selectable" onOpenLink={v.openLink} text={props.text!} />
    </Show>
  );
}
export function Notice(props: { children: JSX.Element; bad?: boolean }) {
  return (
    <div class="notice" classList={{ bad: !!props.bad }} role={props.bad ? "alert" : "status"}>
      <Icon name="alert" />
      <div>{props.children}</div>
    </div>
  );
}
export function ProviderSelect(props: {
  value: string;
  onChange: (value: string) => void;
  empty?: string;
  disabled?: boolean;
}) {
  const v = useView();
  return (
    <select
      class="iw-select"
      aria-label="厂商"
      disabled={props.disabled}
      value={props.value}
      onChange={(e) => props.onChange(e.currentTarget.value)}
    >
      <Show when={props.empty}>
        <option value="">{props.empty}</option>
      </Show>
      <For each={Object.values(v.board.providers)}>
        {(p) => (
          <option disabled={!p.available} value={p.id} selected={p.id === props.value}>
            {p.name}
            {p.available ? "" : " · " + p.reason}
          </option>
        )}
      </For>
    </select>
  );
}
export function ModelFields(p: {
  vendor: string;
  inherited?: { model: string; effort: string };
  model: string;
  setModel: (m: string) => void;
  effort: string;
  setEffort: (e: string) => void;
}) {
  const v = useView();
  const info = () => v.board.providers[p.vendor];
  const options = (list: string[] | undefined, value: string) => [
    ...new Set([...(list ?? []), value].filter(Boolean)),
  ];
  return (
    <div class="form-pair">
      <Field name="模型">
        <ModelSelect
          provider={info()}
          inherited={p.inherited?.model}
          value={p.model}
          onChange={(el) => p.setModel(el.value)}
        />
      </Field>
      <Field name="思考强度">
        <select class="iw-select" value={p.effort} onChange={(e) => p.setEffort(e.currentTarget.value)}>
          <option value="">{p.inherited?.effort ? "项目默认 · " + p.inherited.effort : "跟随厂商"}</option>
          <For each={options(info()?.efforts, p.effort)}>
            {(m) => (
              <option value={m} selected={m === p.effort}>
                {m}
              </option>
            )}
          </For>
        </select>
      </Field>
    </div>
  );
}
export function ProjectSelect(p: { value: string; set: (id: string) => void; empty?: string }) {
  const v = useView();
  return (
    <select
      class="iw-select"
      aria-label="项目"
      value={p.value}
      onChange={(e) => p.set(e.currentTarget.value)}
    >
      <Show when={p.empty}>
        <option value="">{p.empty}</option>
      </Show>
      <For each={v.projects()}>
        {(proj) => (
          <option value={proj.id} disabled={proj.missing} selected={proj.id === p.value}>
            {proj.name}
            {proj.missing ? " · 找不到路径" : ""}
          </option>
        )}
      </For>
    </select>
  );
}

function ImagePreview(p: { file: FileRef }) {
  const v = useView();
  const [src] = createResource(
    () => p.file,
    async (ref) => {
      try {
        const data = await v.io.file(ref);
        const url = URL.createObjectURL(new Blob([new Uint8Array(data)], { type: ref.mime }));
        return url;
      } catch (e) {
        v.message(e);
        return "";
      }
    },
  );
  createEffect(() => {
    const url = src();
    if (url) onCleanup(() => URL.revokeObjectURL(url));
  });
  const [large, zoom] = createSignal(false);
  return (
    <Show when={src()}>
      {(url) => (
        <button
          class="image-viewer"
          classList={{ large: large() }}
          onClick={() => zoom(!large())}
          onKeyDown={(e) => {
            if (e.key === "Escape") zoom(false);
          }}
          aria-label={large() ? "缩小截图" : "查看截图"}
        >
          <img src={url()} alt={p.file.name} />
        </button>
      )}
    </Show>
  );
}
export function Files(p: {
  items?: FileRef[];
  remove?: (i: number) => void;
  preview?: boolean;
  vendor?: string;
}) {
  const v = useView();
  const provider = () => (p.vendor ? v.board.providers[p.vendor] : undefined);
  const pathOnly = () =>
    provider()?.image_support_known &&
    !provider()?.images &&
    p.items?.some((f) => f.mime.startsWith("image/"));
  async function save(f: FileRef) {
    try {
      await v.io.call("save", "file", { name: f.name, keyword: JSON.stringify(f) });
    } catch (e) {
      v.message(e);
    }
  }
  return (
    <Show when={p.items?.length}>
      <div class="files">
        <For each={p.items}>
          {(f, i) => (
            <div class="file-group">
              <Show when={p.preview && f.mime.startsWith("image/")}>
                <ImagePreview file={f} />
              </Show>
              <div class="file">
                <button title={"另存为 " + f.name} onClick={() => save(f)}>
                  <Icon name="file" />
                  <span class="clipped">{f.name}</span>
                  <span class="sub">{formatSize(f.size)}</span>
                </button>
                <Show
                  when={p.remove}
                  fallback={<IconButton icon="arrowDown" label="另存为" onClick={() => save(f)} />}
                >
                  <IconButton icon="close" label="移除附件" onClick={() => p.remove?.(i())} />
                </Show>
              </div>
            </div>
          )}
        </For>
        <Show when={pathOnly()}>
          <span class="sub file-hint" role="status">
            {provider()?.name} 不支持直接接收图片，
            {p.remove ? "图片将以本机文件路径提供" : "图片以本机文件路径提供"}
          </span>
        </Show>
      </div>
    </Show>
  );
}

export function createAttachments(state: Input) {
  const v = useView();
  const [files, setFiles] = state.files;
  const [pending, setPending] = state.pending;
  const append = (fs: FileRef[]) => setFiles((a) => [...a, ...fs]);
  const remove = (index: number) => setFiles((fs) => fs.filter((_, i) => i !== index));
  const sent = (count: number) => setFiles((files) => files.slice(count));
  async function load(fn: () => Promise<FileRef[]>) {
    setPending((n) => n + 1);
    try {
      append(await fn());
    } catch (e) {
      v.message(e);
    } finally {
      setPending((n) => n - 1);
    }
  }
  const pick = () => load(() => v.io.call<FileRef[]>("pick", "files"));
  function paste(e: ClipboardEvent) {
    const items = Array.from(e.clipboardData?.files ?? []);
    if (!items.length) {
      // WebKitGTK 对系统图片及文件地址的粘贴事件可能不给 File。保留浏览器的普通文本粘贴。
      const types = e.clipboardData?.types;
      if (
        e.isTrusted &&
        navigator.platform.startsWith("Linux") &&
        (!types?.length || types.includes("text/uri-list"))
      ) {
        void load(() => v.io.call<FileRef[]>("pick", "clipboard"));
      }
      return;
    }
    e.preventDefault();
    if (items.some((f) => f.size > 20 * 1024 * 1024)) {
      v.message("单个附件不能超过 20 MB");
      return;
    }
    void load(() =>
      Promise.all(items.map(async (f) => v.io.upload(new Uint8Array(await f.arrayBuffer()), f.name))),
    );
  }
  createEffect(() => {
    const d = v.dropped();
    const incoming = d.incoming;
    if (incoming) {
      void load(() => incoming);
      v.drop({});
    } else if (d.files?.length) {
      append(d.files);
      v.drop({});
    }
  });
  return { files, pending, remove, pick, paste, sent };
}

export function Composer(p: {
  placeholder: string;
  onSend: (text: string, files: FileRef[]) => Promise<boolean>;
  home?: boolean;
  task?: Task;
  disabled?: boolean;
}) {
  const v = useView();
  const state = v.inputs.composer(p.task?.id);
  const a = createAttachments(state);
  const runtime = useComposerRuntime(() => p.task);
  const [saving, setSaving] = state.saving;
  const problem = () => {
    if (p.home) return v.projects().some((proj) => !proj.missing) && runtime.issue();
    return runtime.provider()?.available && runtime.outdated() && runtime.issue();
  };
  const hint = () => problem() || runtime.notice();
  const [text, type] = state.text;
  const [busy, setBusy] = state.busy;
  let input!: HTMLTextAreaElement;
  const autoHeight = window.CSS?.supports?.("field-sizing", "content");
  function resize() {
    if (!input?.isConnected || autoHeight) return;
    input.style.height = "auto";
    input.style.height = Math.min(input.scrollHeight, 200) + "px";
  }
  const allowed = createMemo(
    () =>
      !p.disabled &&
      !busy() &&
      !saving() &&
      !problem() &&
      !a.pending() &&
      (!!text().trim() || (!p.home && a.files().length > 0)),
  );
  async function send() {
    if (!allowed()) return;
    const files = a.files();
    setBusy(true);
    try {
      if (await p.onSend(text(), files)) {
        type("");
        // 本次发送之后拖进来的文件属于下一条消息。
        a.sent(files.length);
        queueMicrotask(resize);
      }
    } finally {
      setBusy(false);
      queueMicrotask(() => input.focus());
    }
  }
  onMount(() => {
    if (p.home) input.focus();
    resize();
  });
  createEffect(() => {
    v.quickInput();
    if (p.home) queueMicrotask(() => input?.focus());
  });
  return (
    <div class="composer">
      <Files items={a.files()} vendor={runtime.vendor()} remove={busy() ? undefined : a.remove} />
      <textarea
        data-accept-files
        aria-label={p.home ? "说出想法" : "插话"}
        placeholder={p.placeholder}
        value={text()}
        rows={p.home ? 3 : 2}
        ref={input}
        disabled={busy()}
        onInput={(e) => {
          type(e.currentTarget.value);
          resize();
        }}
        onPaste={a.paste}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey && !e.isComposing && e.keyCode !== 229) {
            e.preventDefault();
            void send();
          }
        }}
      />
      <div class="composer-tools">
        <Button class="iw-pill" variant="ghost" onClick={a.pick} disabled={busy() || !!a.pending()}>
          <Icon name="paperclip" />
          {a.pending() ? "正在添加" : "添加附件"}
        </Button>
        <ComposerRuntime runtime={runtime} disabled={!!p.disabled || busy() || saving()} saving={setSaving} />
        <span class="space" />
        <span class="sub key-note">⇧ Enter 换行</span>
        <button class="iw-send" aria-label="发送" disabled={!allowed()} onClick={send}>
          <Icon name="arrowUp" size={19} />
        </button>
      </div>
      <Show when={hint()}>
        <div class="runtime-issue" role="status">
          <span>{hint()}</span>
          <Show when={p.home && runtime.provider()?.available === false}>
            <For each={Object.values(v.board.providers).filter((provider) => provider.available)}>
              {(provider) => (
                <Button
                  variant="link"
                  disabled={!!p.disabled || busy()}
                  onClick={() => {
                    void runtime.select({ vendor: provider.id, model: "" });
                    input.focus();
                  }}
                >
                  使用 {provider.name}
                </Button>
              )}
            </For>
          </Show>
          <Button
            variant="link"
            disabled={runtime.loading()}
            onClick={() => v.act("detect", {}, "已开始重新检测")}
          >
            重新检测
          </Button>
        </div>
      </Show>
    </div>
  );
}

export function TimelineRow(p: { m: Message; vendor?: string }) {
  const name = () => roleNames[p.m.role] ?? p.m.role;
  return (
    <div class="timeline-row" data-role={p.m.role}>
      <Show
        when={p.m.role === "thought" || p.m.role === "tool"}
        fallback={
          <>
            <div class="row">
              <strong>{name()}</strong>
              <time>{time(p.m.at)}</time>
            </div>
            <Show
              when={["agent", "subagent", "plan", "subagent_plan"].includes(p.m.role)}
              fallback={<p class="prose">{p.m.text}</p>}
            >
              <Rich text={p.m.text} />
            </Show>
          </>
        }
      >
        <details>
          <summary>
            {name()} · {p.m.text.split("\n", 1)[0].slice(0, 90)}
          </summary>
          <pre>{p.m.text}</pre>
        </details>
      </Show>
      <Files items={p.m.files} vendor={p.m.role === "user" ? p.vendor : undefined} preview />
    </div>
  );
}

export function Shortcut() {
  const v = useView();
  return (
    <Show when={v.board.settings.shortcut}>
      <kbd title="从其他应用唤起输入框">{shortcutLabel(v.board.settings.shortcut)}</kbd>
    </Show>
  );
}

export function followBottom(container: () => HTMLElement, dependency: () => unknown) {
  let follow = true;
  onMount(() => {
    const el = container();
    const update = () => {
      follow = el.scrollHeight - el.clientHeight - el.scrollTop < 72;
    };
    el.addEventListener("scroll", update);
    onCleanup(() => el.removeEventListener("scroll", update));
  });
  createEffect(() => {
    dependency();
    untrack(() => {
      if (follow)
        queueMicrotask(() => {
          const el = container();
          if (el) el.scrollTop = el.scrollHeight;
        });
    });
  });
}
