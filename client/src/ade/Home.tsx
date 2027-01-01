import { For, Show, createMemo, createSignal } from "solid-js";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { ConfirmDialog } from "../ui/Dialog";
import { useView } from "./controller";
import {
  Composer,
  Field,
  Files,
  Notice,
  ProjectSelect,
  Rich,
  Shortcut,
  StatusPill,
  Title,
  followBottom,
} from "./Common";
import { ended, errorText, time, type Idea, type Placement, type Task } from "./model";

export function Home() {
  const v = useView();
  const ideas = createMemo(() =>
    Object.values(v.board.ideas).sort((a, b) => a.original.at - b.original.at || a.id.localeCompare(b.id)),
  );
  const empty = () => ideas().length === 0;
  let list!: HTMLDivElement;
  followBottom(
    () => list,
    () => [
      ideas().length,
      ideas().at(-1)?.reply,
      Object.values(v.timeline(v.board.reception.current)).at(-1)?.text,
    ],
  );
  const send = (text: string, files: unknown[]) => {
    const { vendor, model } = v.ideaChoice();
    return v.act("submit_idea", { text, files, ...(vendor && { vendor }), ...(model && { model }) });
  };
  return (
    <div class="page home">
      <Title title="总入口">
        <Shortcut />
      </Title>
      <div class="home-main" classList={{ welcome: empty() }}>
        <div class="ideas scroll" ref={list}>
          <div class="content">
            <For each={ideas()}>{(idea) => <IdeaCard idea={idea} />}</For>
          </div>
        </div>
        <div class="entry">
          <Show when={empty()}>
            <div class="greeting">
              <svg width="88" height="44" viewBox="0 0 88 44" fill="none" aria-hidden="true">
                <path
                  d="M10 22H32C49 22 38 8 56 8H77M32 22C49 22 38 36 56 36H77"
                  stroke="var(--line)"
                  stroke-width="2"
                />
                <rect x="2" y="14" width="16" height="16" rx="5" fill="var(--brand)" />
                <circle cx="38" cy="22" r="5" stroke="var(--brand)" fill="var(--bg)" stroke-width="2" />
                <rect x="69" y="1" width="14" height="14" rx="4" fill="var(--acc)" />
                <rect x="69" y="29" width="14" height="14" rx="4" fill="var(--mus)" />
              </svg>
              <h2>想做点什么？</h2>
              <p>说说你想要的结果，iWork 会把它分派到合适的项目和任务。</p>
            </div>
          </Show>
          <Show when={v.board.reception.queue.length > 0}>
            <div class="queue-note">还有 {v.board.reception.queue.length} 条想法在排队</div>
          </Show>
          <Composer home placeholder="描述想法，或询问哪些任务在等你…" onSend={send} disabled={!v.ready()} />
          <Show when={!v.projects().length}>
            <div class="home-hint">
              <Button variant="link" onClick={() => v.projectPage()}>
                <Icon name="plus" />
                添加第一个项目
              </Button>
              <span>也可以直接拖入文件夹</span>
            </div>
          </Show>
        </div>
      </div>
    </div>
  );
}

function IdeaCard(p: { idea: Idea }) {
  const v = useView();
  const [moving, setMoving] = createSignal(false);
  const [selecting, choose] = createSignal(false);
  const task = () => v.board.tasks[p.idea.task];
  const live = () =>
    Object.values(v.timeline(p.idea.id))
      .map((m) => m.text)
      .join("");
  const reply = () => (p.idea.done ? p.idea.reply : p.idea.reply + live());
  async function pick(index: number) {
    if (selecting()) return;
    choose(true);
    await v.act("select_placement", { id: p.idea.id, index });
    choose(false);
  }
  return (
    <article class="idea">
      <div class="user-line">
        <div>
          <p class="prose">{p.idea.original.text}</p>
          <Files items={p.idea.original.files} vendor={p.idea.vendor} />
          <Show when={p.idea.images_by_path}>
            <span class="sub file-hint" role="status">
              所选模型不接收图片，本次仅提供图片的本机文件路径。
            </span>
          </Show>
        </div>
      </div>
      <div class="row idea-meta">
        <strong>iWork</strong>
        <time>{time(p.idea.original.at)}</time>
        <Show when={p.idea.vendor && p.idea.actual_model}>
          <span class="sub clipped">
            {v.providerName(p.idea.vendor!)} · {p.idea.actual_model}
          </span>
        </Show>
      </div>
      <Show when={!p.idea.done && !reply()}>
        <div class="working">
          <i />
          {v.board.reception.current === p.idea.id ? "正在判断归属" : "已排队"}
        </div>
      </Show>
      <Rich text={reply()} />
      <Show when={p.idea.error}>
        <Notice bad>{p.idea.error}</Notice>
      </Show>
      <Show when={p.idea.done && !p.idea.dispatched && !v.projects().length}>
        <Button onClick={() => v.projectPage()}>添加项目</Button>
      </Show>
      <Show when={p.idea.candidates.length}>
        <div class="placements">
          <strong>把这条想法放在哪里？</strong>
          <For each={p.idea.candidates}>
            {(choice, i) => (
              <button class="candidate" disabled={selecting()} onClick={() => pick(i())}>
                <PlacementText item={choice} />
                <Icon name="chevronRight" />
              </button>
            )}
          </For>
        </div>
      </Show>
      <Show when={p.idea.receipt}>
        {(r) => (
          <section class="receipt">
            <div class="row">
              <button class="task-link" onClick={() => v.tree(p.idea.task, true)}>
                <Icon name="branch" />
                {r().title}
              </button>
              <span class="space" />
              <Show when={task()}>{(t) => <StatusPill task={t()} />}</Show>
            </div>
            <PlacementText item={r()} hideTitle />
            <Show when={task() && !ended(task()) && task().status !== "cancelling"}>
              <Button variant="link" onClick={() => setMoving(true)}>
                改归属
              </Button>
            </Show>
          </section>
        )}
      </Show>
      <Show when={moving() && task()} keyed>
        {(t) => <Move idea={p.idea} task={t} close={() => setMoving(false)} />}
      </Show>
    </article>
  );
}

function PlacementText(p: { item: Placement; hideTitle?: boolean }) {
  const v = useView();
  const parent = () => v.board.tasks[p.item.parent]?.title;
  return (
    <div class="placement-copy">
      <Show when={!p.hideTitle}>
        <strong>{p.item.title}</strong>
      </Show>
      <div class="sub">
        {v.projectName(p.item.project)} · {p.item.location}
        {parent() ? " · " + parent() : ""} · {v.providerName(p.item.vendor)}
      </div>
      <p>{p.item.reason}</p>
      <Show when={p.item.background}>
        <p>补充背景　{p.item.background}</p>
      </Show>
    </div>
  );
}

function Move(p: { idea: Idea; task: Task; close: () => void }) {
  const v = useView();
  const [project, setProject] = createSignal(p.task.project);
  const [parent, setParent] = createSignal(p.task.parent);
  const [error, fail] = createSignal("");
  const [busy, saving] = createSignal(false);
  const targets = () =>
    Object.values(v.board.tasks).filter((t) => t.id !== p.task.id && t.project === project() && !ended(t));
  async function submit() {
    saving(true);
    try {
      await v.cmd("reassign", { id: p.idea.id, project: project(), parent: parent() });
      p.close();
    } catch (e) {
      fail(errorText(e));
    } finally {
      saving(false);
    }
  }
  return (
    <ConfirmDialog
      title="更改任务归属"
      form
      error={error()}
      confirmLabel="取消原任务并重建"
      confirmDisabled={busy()}
      onCancel={p.close}
      onConfirm={submit}
    >
      <div class="stack">
        <p>
          将取消「{p.task.title}
          」及未结束的子任务，在新位置用同一份原话和目标重建。已有改动留在原工作区，不会搬运。
        </p>
        <Field name="新项目">
          <ProjectSelect
            value={project()}
            set={(id) => {
              setProject(id);
              setParent("");
            }}
          />
        </Field>
        <Field name="新位置">
          <select class="iw-select" value={parent()} onChange={(e) => setParent(e.currentTarget.value)}>
            <option value="">独立任务</option>
            <For each={targets()}>
              {(t) => (
                <option value={t.id} selected={t.id === parent()}>
                  作为「{t.title}」的子任务
                </option>
              )}
            </For>
          </select>
        </Field>
      </div>
    </ConfirmDialog>
  );
}
