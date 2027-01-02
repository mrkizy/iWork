import {
  For,
  Match,
  Show,
  Switch,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  onMount,
} from "solid-js";
import { Button, IconButton } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { useView } from "./controller";
import { Empty, Field, Files, Notice, Rich, Title, createAttachments } from "./Common";
import { Evidence } from "./Evidence";
import {
  errorText,
  kinds,
  orderLetters,
  time,
  type Answer,
  type FormField,
  type Letter,
  type Table,
} from "./model";

const states = { pending: "待答复", answered: "已答复", withdrawn: "已撤回", unread: "未读", read: "已读" };
const actions: Table<string> = {
  yes: "同意",
  no: "不同意",
  accept: "通过",
  merge: "通过并合入",
  return: "退回",
  continue: "继续",
  abandon: "放弃",
  decline: "不回答",
};

function category(l: Letter) {
  if (l.kind !== "form") return l.kind;
  const properties = Object.values(l.body.requestedSchema?.properties ?? {});
  return properties.some((f) => f.type === "array" || f.enum || f.oneOf || f.anyOf) ? "choice" : "confirm";
}
export function Inbox() {
  const v = useView();
  const [tab, setTab] = createSignal(
    v.board.letters[v.currentLetter()]?.state === "pending" || !v.currentLetter() ? "pending" : "all",
  );
  const [filter, kind] = createSignal("all");
  const rows = createMemo(() =>
    Object.values(v.board.letters)
      .filter(
        (l) =>
          (tab() === "all" ||
            (tab() === "pending" && l.state === "pending") ||
            (tab() === "notice" && l.kind === "notice")) &&
          (filter() === "all" || category(l) === filter()),
      )
      .sort(orderLetters),
  );
  const current = createMemo(() => rows().find((l) => l.id === v.currentLetter()) ?? rows()[0]);
  function move(step: number) {
    const n = rows().findIndex((l) => l.id === current()?.id);
    const next = rows()[n + step];
    if (!next) return;
    const hadFocus = document.activeElement?.matches('[role="listbox"] > button[role="option"]');
    v.selectLetter(next.id);
    if (hadFocus)
      queueMicrotask(() =>
        document.getElementById("letter-" + current()?.id)?.focus({ preventScroll: true }),
      );
  }
  function completed(id: string) {
    const next = rows().find(
      (l) => l.id !== id && (tab() === "notice" ? l.state === "unread" : l.state === "pending"),
    );
    if (next) v.selectLetter(next.id);
  }
  const keys = (e: KeyboardEvent) => {
    if (
      e.defaultPrevented ||
      e.isComposing ||
      e.ctrlKey ||
      e.metaKey ||
      e.altKey ||
      (e.target as HTMLElement)?.closest?.("input,textarea,select,[contenteditable]")
    )
      return;
    if (["ArrowDown", "j", "ArrowUp", "k"].includes(e.key)) {
      e.preventDefault();
      move(e.key === "ArrowDown" || e.key === "j" ? 1 : -1);
    }
  };
  onMount(() => document.addEventListener("keydown", keys));
  onCleanup(() => document.removeEventListener("keydown", keys));
  return (
    <div class="page">
      <Title title="收件箱" detail={v.pending() + " 封待答复"}>
        <span class="sub key-note">↑ ↓ 切换　数字键选择　R 回复　⌘ / Ctrl + Enter 发送</span>
      </Title>
      <div class="split">
        <aside class="list-panel">
          <div class="list-controls">
            <div class="segments">
              <For
                each={[
                  ["pending", "待答复"],
                  ["notice", "通知"],
                  ["all", "全部"],
                ]}
              >
                {([s, name]) => (
                  <button
                    aria-pressed={tab() === s}
                    onClick={() => {
                      setTab(s);
                      kind("all");
                      v.selectLetter("");
                    }}
                  >
                    {name}
                  </button>
                )}
              </For>
            </div>
            <Show when={tab() !== "notice"}>
              <select
                class="iw-select"
                aria-label="按类型筛选"
                value={filter()}
                onChange={(e) => {
                  const k = e.currentTarget.value;
                  kind(k);
                  if (k === "notice") setTab("all");
                  v.selectLetter("");
                }}
              >
                <option value="all">所有类型</option>
                <For each={Object.entries(kinds).filter(([key]) => key !== "form")}>
                  {([id, name]) => <option value={id}>{name}</option>}
                </For>
              </select>
            </Show>
          </div>
          <LetterList rows={rows()} selected={current()} />
        </aside>
        <Show
          when={current()?.id}
          keyed
          fallback={
            <Empty title={tab() === "pending" ? "没有待答复的信" : "这里还没有信件"}>
              需要你决定时，信件会出现在这里。
            </Empty>
          }
        >
          {(id) => <LetterView id={id} after={() => completed(id)} />}
        </Show>
      </div>
    </div>
  );
}

// 仅限制长信件列表的 DOM 数量。行号始终按完整筛选结果计算。
function LetterList(p: { rows: Letter[]; selected?: Letter }) {
  const v = useView();
  let list!: HTMLDivElement;
  const large = createMemo(() => p.rows.length > 64);
  const [pitch, stride] = createSignal(128);
  const [top, offset] = createSignal(0);
  const [height, resize] = createSignal(680);
  const margin = 8;
  const count = createMemo(() => Math.ceil(height() / pitch()) + 1 + 2 * margin);
  const first = createMemo(() =>
    large() ? Math.max(0, Math.min(Math.floor(top() / pitch()) - margin, p.rows.length - count())) : 0,
  );
  const mounted = createMemo(() => (large() ? p.rows.slice(first(), first() + count()) : p.rows));
  const index = createMemo(() => (p.selected ? p.rows.indexOf(p.selected) : -1));
  const selectedId = createMemo(() => p.selected?.id);
  function measure() {
    if (!list) return;
    if (list.clientHeight) resize(list.clientHeight);
    const head = list.querySelector("button");
    const next = head?.nextElementSibling;
    if (large() && head && next) {
      const measured = next.getBoundingClientRect().top - head.getBoundingClientRect().top;
      if (measured > 0) stride(measured);
    }
  }
  function reveal() {
    const i = index();
    if (i < 0) return;
    if (!large()) {
      if (!i) list.scrollTop = 0;
      list.querySelectorAll("button")[i]?.scrollIntoView?.({ block: "nearest" });
      return;
    }
    const y = i * pitch();
    if (y < list.scrollTop) list.scrollTop = y;
    else if (y + pitch() > list.scrollTop + height()) list.scrollTop = y + pitch() - height();
    offset(list.scrollTop);
  }
  onMount(() => {
    const observer = new ResizeObserver(measure);
    observer.observe(list);
    onCleanup(() => observer.disconnect());
  });
  createEffect(on(large, measure));
  createEffect(on([index, selectedId, pitch, height, large], reveal));

  return (
    <div
      ref={list}
      class="scroll list"
      classList={{ "long-inbox": large() }}
      role="listbox"
      aria-label="信件列表"
      onScroll={() => offset(list.scrollTop)}
    >
      <Show when={large()}>
        <div aria-hidden="true" style={{ height: first() * pitch() + "px" }} />
      </Show>
      <For each={mounted()} fallback={<div class="list-empty">没有符合条件的信件</div>}>
        {(l, i) => (
          <button
            id={"letter-" + l.id}
            role="option"
            aria-selected={selectedId() === l.id}
            aria-setsize={p.rows.length}
            aria-posinset={first() + i() + 1}
            onClick={() => v.selectLetter(l.id)}
          >
            <span class="row">
              <span class="tag" data-kind={category(l)}>
                {kinds[category(l)]}
              </span>
              <span class="sub">{states[l.state]}</span>
              <span class="space" />
              <time>{time(l.created)}</time>
            </span>
            <strong>{l.title}</strong>
            <span class="sub clipped">{v.board.tasks[l.task]?.title ?? "总入口"}</span>
          </button>
        )}
      </For>
      <Show when={large()}>
        <div aria-hidden="true" style={{ height: (p.rows.length - first() - mounted().length) * pitch() + "px" }} />
      </Show>
    </div>
  );
}

function options(schema?: FormField) {
  return (
    schema?.oneOf ??
    schema?.anyOf ??
    schema?.enum?.map((value, i) => ({ const: value, title: schema?.enumNames?.[i] ?? value })) ??
    []
  );
}

function fieldText(field: FormField | undefined, value: unknown): string {
  if (Array.isArray(value)) return value.map((item) => fieldText(field?.items, item)).join("、");
  if (typeof value === "boolean") return value ? "是" : "否";
  return options(field).find((o) => o.const === value)?.title ?? String(value ?? "");
}

function Answered(p: { l: Letter; answer: Answer }) {
  const v = useView();
  const names = () =>
    p.answer.selected.map((i) => p.l.body.options?.[i]?.name ?? p.l.body.topics?.[i]?.title).join("、");
  const form = () => p.l.kind === "form" && p.answer.action === "accept";
  const fields = () => p.l.body.requestedSchema?.properties;
  return (
    <section class="receipt answered">
      <div class="row">
        <strong>你的答复</strong>
        <time>{time(p.l.answered_at ?? 0)}</time>
      </div>
      <Show
        when={form()}
        fallback={
          <p class="prose">{[actions[p.answer.action], names(), p.answer.text].filter(Boolean).join("　")}</p>
        }
      >
        <dl class="facts">
          <For each={Object.entries(p.answer.fields ?? {})} fallback={<dd>已确认</dd>}>
            {([k, v]) => (
              <>
                <dt>{fields()?.[k]?.title || k}</dt>
                <dd class="prose">{fieldText(fields()?.[k], v)}</dd>
              </>
            )}
          </For>
        </dl>
      </Show>
      <Files
        items={p.answer.files}
        vendor={v.board.tasks[p.l.task]?.vendor ?? v.board.reception.vendor}
        preview
      />
    </section>
  );
}

function FormHistory(p: { letter: Letter }) {
  const schema = () => p.letter.body.requestedSchema;
  return (
    <For each={Object.entries(schema()?.properties ?? {})}>
      {([name, field]) => {
        const list = options(field.type === "array" ? field.items : field);
        return (
          <div>
            <strong>
              {field.title || name}
              {schema()?.required?.includes(name) ? " *" : ""}
            </strong>
            <Show when={field.description}>
              <p class="prose">{field.description}</p>
            </Show>
            <Show when={list.length}>
              <p class="sub">选项　{list.map((o) => o.title).join("、")}</p>
            </Show>
          </div>
        );
      }}
    </For>
  );
}

function FormInput(p: {
  name: string;
  field: FormField;
  required: boolean;
  set: (value: unknown) => void;
  value: unknown;
}) {
  const f = () => p.field;
  const choices = () => options(f());
  const included = (s: string) => Array.isArray(p.value) && p.value.includes(s);
  return (
    <Field name={(f().title || p.name) + (p.required ? " *" : "")} hint={f().description}>
      <Switch
        fallback={
          <input
            class="iw-input"
            value={String(p.value ?? "")}
            required={p.required}
            minLength={f().minLength}
            maxLength={f().maxLength}
            onInput={(e) => p.set(e.currentTarget.value)}
          />
        }
      >
        <Match when={choices().length}>
          <select
            class="iw-select"
            value={String(p.value ?? "")}
            onChange={(e) => p.set(e.currentTarget.value || undefined)}
          >
            <option value="">请选择</option>
            <For each={choices()}>
              {(o) => (
                <option value={o.const} selected={p.value === o.const}>
                  {o.title}
                </option>
              )}
            </For>
          </select>
        </Match>
        <Match when={f().type === "boolean"}>
          <input type="checkbox" checked={!!p.value} onChange={(e) => p.set(e.currentTarget.checked)} />
        </Match>
        <Match when={f().type === "integer" || f().type === "number"}>
          <input
            type="number"
            class="iw-input"
            step={f().type === "integer" ? 1 : "any"}
            min={f().minimum}
            max={f().maximum}
            value={String(p.value ?? "")}
            onInput={(e) => p.set(e.currentTarget.value === "" ? undefined : e.currentTarget.valueAsNumber)}
          />
        </Match>
        <Match when={f().type === "array"}>
          <select
            class="iw-select"
            multiple
            onChange={(e) => p.set(Array.from(e.currentTarget.selectedOptions).map((o) => o.value))}
          >
            <For each={options(f().items)}>
              {(o) => (
                <option value={o.const} selected={included(o.const)}>
                  {o.title}
                </option>
              )}
            </For>
          </select>
        </Match>
      </Switch>
    </Field>
  );
}

function LetterView(p: { id: string; after: () => void }) {
  const v = useView();
  const l = () => v.board.letters[p.id];
  const body = () => l().body;
  const task = () => v.board.tasks[l().task];
  const kind = () => l().kind;
  const can = () => l().state === "pending";
  const state = v.inputs.answer(l());
  const [selected, choose] = state.selected;
  const [text, type] = state.text;
  const [action, decide] = state.action;
  const [error, fail] = createSignal("");
  const [busy, waiting] = state.busy;
  const [fields, fill] = state.fields;
  const a = createAttachments(state);
  let visible = true;
  onCleanup(() => {
    visible = false;
  });
  let input: HTMLTextAreaElement | undefined;
  function toggle(i: number) {
    if (!can()) return;
    const items = selected();
    if (kind() === "choice" && body().options?.[i]) choose(items[0] === i ? [] : [i]);
    if (kind() === "topics" && body().topics?.[i])
      choose(items.includes(i) ? items.filter((n) => n !== i) : [...items, i].sort((a, b) => a - b));
  }
  async function submit(value = action(), chosen = selected()) {
    if (!can() || busy() || a.pending()) return;
    if (value === "return" && !text().trim()) {
      fail("退回时请填写意见。");
      input?.focus();
      return;
    }
    // 另一端可能先答完，订阅更新会把当前信件从列表和答复区一起移走。
    const title = l().title;
    const answer = {
      action: value,
      text: text(),
      selected: chosen,
      fields: kind() === "form" && value === "accept" ? fields() : null,
    };
    waiting(true);
    fail("");
    try {
      await v.cmd("reply", { id: p.id, answer, files: a.files() });
      if (visible) p.after();
    } catch (e) {
      v.notify(`答复「${title}」时出错。${errorText(e)}`);
    } finally {
      waiting(false);
    }
  }
  async function read() {
    if ((await v.act("read_letter", { id: p.id })) && visible) p.after();
  }
  const all = () => body().topics?.map((_, i) => i) ?? [];
  function key(e: KeyboardEvent) {
    if (e.isComposing || e.defaultPrevented || !l()) return;
    const target = e.target as HTMLElement;
    if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
      if (can()) {
        e.preventDefault();
        void submit(kind() === "form" ? "accept" : action());
      }
      return;
    }
    if (e.key === "Escape" && target === input) {
      input.blur();
      return;
    }
    if (e.ctrlKey || e.altKey || e.metaKey || target?.closest?.("input,textarea,select,[contenteditable]"))
      return;
    if (kind() === "notice" && l().state === "unread" && e.key === "Enter") {
      e.preventDefault();
      void read();
      return;
    }
    if (!can()) return;
    const n = Number(e.key);
    if (n > 0 && n <= 9) {
      e.preventDefault();
      if (kind() === "confirm" && n <= 2) decide(n === 1 ? "yes" : "no");
      else if (kind() === "review" && n <= (task()?.write_code ? 3 : 2))
        decide((task()?.write_code ? ["merge", "accept", "return"] : ["accept", "return"])[n - 1]);
      else if (kind() === "resume" && n <= 2) decide(n === 1 ? "continue" : "abandon");
      else toggle(n - 1);
    } else if (e.key === "a" && kind() === "topics") {
      e.preventDefault();
      choose(selected().length === all().length ? [] : all());
    } else if (e.key === "r") {
      e.preventDefault();
      input?.focus();
    } else if (e.key === "Enter" && !target?.closest?.("button,summary")) {
      e.preventDefault();
      if (kind() === "form") void submit("accept");
      else void submit();
    }
  }
  onMount(() => document.addEventListener("keydown", key));
  onCleanup(() => document.removeEventListener("keydown", key));

  const button = (label: string, act: string, primary = false) => (
    <Button
      disabled={busy() || !!a.pending()}
      class={action() === act && act ? "picked" : ""}
      variant={primary ? "primary" : "default"}
      onClick={() => submit(act)}
    >
      {label}
    </Button>
  );
  const general = () => ["choice", "confirm", "topics", "review"].includes(kind());
  return (
    <article class="letter">
      <div class="scroll">
        <div class="letter-body">
          <div class="row wrap">
            <span class="tag" data-kind={category(l())}>
              {kinds[category(l())]}
            </span>
            <span class="sub">{states[l().state]}</span>
            <time>{time(l().created)}</time>
            <span class="space" />
            <Show
              when={task()}
              fallback={
                <Button variant="link" onClick={() => v.navigate("home")}>
                  查看总入口
                </Button>
              }
            >
              <Button variant="link" onClick={() => v.tree(l().task)}>
                <Icon name="branch" />
                查看任务树
              </Button>
            </Show>
          </div>
          <h2>{l().title}</h2>
          <Show when={task()} fallback={<span class="sub">总入口 · 厂商提问</span>}>
            {(t) => (
              <div class="row wrap sub">
                <span>{v.projectName(t().project)}</span>
                <span> / </span>
                <button class="text-link" onClick={() => v.tree(l().task, true)}>
                  {t().title}
                </button>
              </div>
            )}
          </Show>
          <Show when={body().situation}>
            <h3>现状</h3>
            <Rich text={body().situation} />
          </Show>
          <Show when={body().question}>
            <h3>请确认</h3>
            <Rich text={body().question} />
          </Show>
          <Rich text={body().description || body().text} />
          <Show when={kind() === "choice"}>
            <div class="choices">
              <For each={body().options}>
                {(option, i) => (
                  <button
                    disabled={!can()}
                    aria-pressed={selected().includes(i())}
                    onClick={() => toggle(i())}
                  >
                    <span class="choice-number">{i() + 1}</span>
                    <div>
                      <strong>{option.name}</strong>
                      <Show when={body().recommendation === option.name}>
                        <span class="recommend tag">推荐</span>
                      </Show>
                      <p>{option.effect}</p>
                      <p class="sub">代价　{option.cost}</p>
                    </div>
                  </button>
                )}
              </For>
            </div>
            <h3>推荐「{body().recommendation}」</h3>
            <Rich text={body().rationale} />
          </Show>
          <Show when={kind() === "topics"}>
            <div class="row">
              <strong>{body().topics?.length} 个议题</strong>
              <span class="space" />
              <Show when={can()}>
                <Button
                  variant="link"
                  onClick={() => choose(selected().length === all().length ? [] : all())}
                >
                  {selected().length === all().length ? "取消全选" : "全选"}
                </Button>
              </Show>
            </div>
            <div class="choices">
              <For each={body().topics}>
                {(topic, i) => (
                  <label class="topic" classList={{ checked: selected().includes(i()) }}>
                    <input
                      type="checkbox"
                      disabled={!can()}
                      checked={selected().includes(i())}
                      onChange={() => toggle(i())}
                    />
                    <div>
                      <strong>{topic.title}</strong>
                      <p>{topic.goal}</p>
                      <p class="sub">
                        {topic.write_code ? "写代码" : "不写代码"}
                        {topic.background ? " · " + topic.background : ""}
                      </p>
                    </div>
                  </label>
                )}
              </For>
            </div>
          </Show>
          <Show when={kind() === "form"}>
            <div class="stack">
              <Rich text={body().message} />
              <Show when={can() && l().source === "runtime_interrupted"}>
                <Notice>原回合已中断。答复后会自动续接，把原问题和你的答复一起送回。</Notice>
              </Show>
              <Show when={can()} fallback={<FormHistory letter={l()} />}>
                <For each={Object.entries(body().requestedSchema?.properties ?? {})}>
                  {([name, field]) => (
                    <FormInput
                      name={name}
                      field={field}
                      required={!!body().requestedSchema?.required?.includes(name)}
                      value={fields()[name]}
                      set={(value) => fill((s) => ({ ...s, [name]: value }))}
                    />
                  )}
                </For>
              </Show>
            </div>
          </Show>
          <Show when={kind() === "review"}>
            <Evidence body={body()} files={l().files} />
          </Show>
          <Show when={body().impact}>
            <h3>等待的影响</h3>
            <Rich text={body().impact} />
          </Show>
          <Show when={kind() !== "review"}>
            <Files items={l().files} preview />
          </Show>
          <Show when={l().answer}>{(answer) => <Answered l={l()} answer={answer()} />}</Show>
        </div>
      </div>
      <Show when={l().state === "unread"}>
        <div class="reply">
          <Button onClick={read} variant="primary">
            标为已读
          </Button>
        </div>
      </Show>
      <Show when={can()}>
        <footer class="reply">
          <Show when={error()}>
            <Notice bad>{error()}</Notice>
          </Show>
          <Show when={general()}>
            <Files items={a.files()} vendor={task()?.vendor ?? v.board.reception.vendor} remove={a.remove} />
            <div class="reply-input">
              <textarea
                data-accept-files
                class="iw-input"
                aria-label="回复内容"
                ref={input}
                rows={2}
                disabled={busy()}
                value={text()}
                onPaste={a.paste}
                onInput={(e) => type(e.currentTarget.value)}
                placeholder={
                  kind() === "review" ? "填写退回意见，或附上验收说明…" : "补充说明，也可以只用文字答复…"
                }
              />
              <IconButton
                icon="paperclip"
                label="添加附件"
                onClick={a.pick}
                disabled={busy() || !!a.pending()}
              />
            </div>
          </Show>
          <div class="row actions wrap">
            <Show when={kind() === "confirm"}>
              {button("同意", "yes", true)}
              {button("不同意", "no")}
            </Show>
            <Show when={kind() === "topics"}>
              <Button disabled={busy() || !!a.pending()} variant="primary" onClick={() => submit("", all())}>
                全部开成子任务
              </Button>
            </Show>
            <Show when={kind() === "review"}>
              <Show when={task()?.write_code}>{button("通过并合入", "merge", true)}</Show>
              {button(task()?.write_code ? "通过但不合入" : "通过", "accept", !task()?.write_code)}
              {button("退回", "return")}
            </Show>
            <Show when={kind() === "resume"}>
              {button("继续", "continue", true)}
              {button("放弃", "abandon")}
            </Show>
            <Show when={kind() === "form"}>
              {button("提交答复", "accept", true)}
              {button("不回答", "decline")}
            </Show>
            <Show
              when={kind() === "choice" || kind() === "topics" || (kind() === "confirm" && !!text().trim())}
            >
              {button(
                kind() === "topics" && selected().length
                  ? "开成 " + selected().length + " 个子任务"
                  : "发送答复",
                "",
                kind() === "choice",
              )}
            </Show>
          </div>
        </footer>
      </Show>
    </article>
  );
}
