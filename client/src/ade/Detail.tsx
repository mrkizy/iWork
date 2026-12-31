import { For, Match, Show, Switch, createSignal, onCleanup, onMount } from "solid-js";
import { Button, IconButton } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { ConfirmDialog } from "../ui/Dialog";
import { useView, type View } from "./controller";
import { Timeline } from "./Timeline";
import { Changes, Evidence } from "./Evidence";
import { TaskModel, type TaskSeed } from "./TaskForm";
import { Composer, Empty, Files, Notice, StatusPill } from "./Common";
import {
  ended,
  kinds,
  orderLetters,
  time,
  units,
  type FileRef,
  type History,
  type Message,
  type Task,
} from "./model";

const outcomes: Record<string, string> = {
  submitted: "已提交",
  review: "等待验收",
  integrated: "已交回上级",
  failed: "检查未通过",
  merged: "已合入",
  accepted: "已通过",
  returned: "已退回",
  interrupted: "检查中断",
  superseded: "有新消息，本次交付已保留",
};
const roleNames: Record<string, string> = {
  user: "你",
  system: "iWork",
  agent: "执行记录",
  subagent: "子代理输出",
  assistant: "执行记录",
  thought: "思考",
  tool: "工具",
  error: "错误",
};

async function saveHistory(v: View, id: string) {
  try {
    const task = v.board.tasks[id];
    const archive = v.board.archives[id];
    const title = task?.title || archive?.title || "记录";
    const entries: Message[] = [];
    let before = 0;
    for (;;) {
      const page = await v.query<History>("history", { id, before });
      entries.unshift(...page.items.map((row) => row.message));
      if (!page.more) break;
      before = page.items[0].seq;
    }
    const lines = ["# " + title];
    if (task) {
      lines.push("## 目标", task.goal, "## 用户原话", task.original, "## 补充背景", task.background);
      const letters = Object.values(v.board.letters).filter((l) => l.task === id);
      const deliveries = Object.values(v.board.deliveries).filter((d) => d.task === id);
      if (letters.length) lines.push("## 信件与答复", JSON.stringify(letters, null, 2));
      if (deliveries.length) lines.push("## 交付", JSON.stringify(deliveries, null, 2));
    }
    lines.push("## 执行记录");
    for (const m of entries) {
      lines.push("### " + (roleNames[m.role] ?? m.role) + " · " + time(m.at), m.text);
      for (const f of m.files) lines.push("附件 " + f.name + " · " + f.sha256);
    }
    const saved = await v.io.call("save", "history", {
      name: title.replace(/[\\/:*?"<>|]/g, "-") + ".md",
      text: lines.join("\n\n"),
    });
    if (saved) v.notify("记录已导出");
  } catch (e) {
    v.message(e);
  }
}

function Meta(p: { task: Task }) {
  const v = useView();
  const t = () => p.task;
  const parent = () => v.board.tasks[t().parent];
  const link = () => v.board.tasks[t().linked];
  const delivery = () => v.board.deliveries[t().delivery];
  return (
    <div class="scroll detail-section">
      <Show when={t().error}>
        <Notice bad>{t().error}</Notice>
      </Show>
      <Show when={parent()}>
        {(q) => (
          <div class="row sub">
            父任务{" "}
            <button class="text-link" onClick={() => v.tree(q().id, true)}>
              {q().title}
            </button>
          </div>
        )}
      </Show>
      <Show when={link()}>
        {(q) => (
          <div class="row sub">
            关联任务{" "}
            <button class="text-link" onClick={() => v.tree(q().id, true)}>
              {q().title}
            </button>
          </div>
        )}
      </Show>
      <h3>目标</h3>
      <p class="prose">{t().goal}</p>
      <Show when={t().original}>
        <h3>用户原话</h3>
        <p class="prose original">{t().original}</p>
      </Show>
      <Files items={t().files} preview />
      <Show when={t().background}>
        <h3>补充背景</h3>
        <p class="prose">{t().background}</p>
      </Show>
      <Show when={t().reason}>
        <h3>{t().parent ? "派生原因" : "分派理由"}</h3>
        <p class="prose">{t().reason}</p>
      </Show>
      <Show when={delivery()}>
        {(d) => (
          <>
            <h3>最新交付</h3>
            <p class="prose">{d().conclusion}</p>
          </>
        )}
      </Show>
      <h3>执行信息</h3>
      <dl class="facts">
        <dt>编号</dt>
        <dd>{t().id}</dd>
        <dt>实际模型</dt>
        <dd>{t().actual_model || "—"}</dd>
        <dt>思考强度</dt>
        <dd>{t().effort || "跟随厂商"}</dd>
        <dt>用量</dt>
        <dd>
          {units.format(t().usage.total)} tokens · 输入 {units.format(t().usage.input)} · 输出{" "}
          {units.format(t().usage.output)} · 缓存 {units.format(t().usage.cached)}
        </dd>
        <dt>创建时间</dt>
        <dd>{time(t().created)}</dd>
        <Show when={t().ended}>
          <dt>结束时间</dt>
          <dd>{time(t().ended!)}</dd>
        </Show>
        <dt>工作目录</dt>
        <dd class="mono">{t().workspace.path || "尚未创建"}</dd>
        <Show when={t().workspace.collection}>
          <dt>接收代码的目录</dt>
          <dd class="mono">{t().workspace.collection}</dd>
        </Show>
        <Show when={t().write_code || t().workspace.collection}>
          <dt>任务分支</dt>
          <dd class="mono">{t().workspace.branch || "—"}</dd>
          <dt>目标分支</dt>
          <dd class="mono">
            {t().workspace.target || "—"}
            {t().workspace.merged ? " · 已合入" : ""}
          </dd>
          <dt>起点提交</dt>
          <dd class="mono">{t().workspace.base || "—"}</dd>
        </Show>
        <Show when={t().prerequisites.length}>
          <dt>前置任务</dt>
          <dd>
            <For each={t().prerequisites}>
              {(id) => (
                <button class="text-link" onClick={() => v.tree(id, true)}>
                  {v.board.tasks[id]?.title || id}
                </button>
              )}
            </For>
          </dd>
        </Show>
      </dl>
      <Show when={t().workspace.dirty_source}>
        <Notice>创建时工作副本有未提交改动，未带入任务。</Notice>
      </Show>
    </div>
  );
}

function Diff(p: { id: string }) {
  const v = useView();
  const [data, show] = createSignal<{ changes: string; diff?: FileRef }>();
  function load() {
    void v.query<{ changes: string; diff?: FileRef }>("changes", { id: p.id }).then(show).catch(v.message);
  }
  onMount(load);
  return (
    <div class="scroll detail-section">
      <div class="row">
        <strong>工作区改动</strong>
        <span class="space" />
        <Button onClick={load}>刷新</Button>
      </div>
      <Show when={data()} keyed>
        {(d) => <Changes summary={d.changes} diff={d.diff} />}
      </Show>
    </div>
  );
}

export function Detail(p: { id: string; create: (seed: TaskSeed) => void }) {
  const v = useView();
  const t = () => v.board.tasks[p.id];
  const [tab, select] = createSignal("目标");
  const [dialog, open] = createSignal("");
  const [count, setCount] = createSignal(0);
  const parent = () => v.board.tasks[t().parent];
  const letters = () =>
    Object.values(v.board.letters)
      .filter((l) => l.task === p.id)
      .sort(orderLetters);
  const deliveries = () =>
    Object.values(v.board.deliveries)
      .filter((d) => d.task === p.id)
      .sort((a, b) => b.number - a.number);
  const retry = () => t().status === "failed" && (!parent() || !ended(parent()));
  const finished = () => ended(t()) || t().status === "cancelling";
  const close = () => v.openDetail("");
  const dismiss = () => open("");
  function key(e: KeyboardEvent) {
    if (e.key === "Escape" && !dialog() && !document.querySelector('[aria-modal="true"]')) close();
  }
  onMount(() => document.addEventListener("keydown", key));
  onCleanup(() => document.removeEventListener("keydown", key));
  async function cancel() {
    try {
      setCount(await v.query<number>("count_cancel", { id: p.id }));
      open("cancel");
    } catch (e) {
      v.message(e);
    }
  }
  async function confirm(op: string) {
    if (await v.act(op, { id: p.id })) {
      dismiss();
      if (op === "delete_history") close();
    }
  }
  return (
    <div
      class="drawer-scrim"
      onClick={(e) => {
        if (e.target === e.currentTarget) close();
      }}
    >
      <section class="drawer" role="dialog" aria-label="任务详情">
        <div class="drawer-top">
          <div class="row">
            <span class="sub clipped">
              {v.projectName(t().project)} · {v.providerName(t().vendor)}
            </span>
            <StatusPill task={t()} />
            <span class="space" />
            <IconButton icon="close" label="关闭详情" onClick={close} />
          </div>
          <h2>{t().title}</h2>
          <div class="row wrap">
            <Show
              when={!finished() || retry()}
              fallback={<Button onClick={() => p.create({ basedOn: t() })}>基于它新建任务</Button>}
            >
              <Show when={["active", "queued", "blocked"].includes(t().status)}>
                <Button onClick={() => p.create({ parent: t() })}>
                  <Icon name="plus" />
                  新建子任务
                </Button>
              </Show>
              <Show when={retry()}>
                <Button variant="primary" onClick={() => v.act("retry_task", { id: p.id })}>
                  重试
                </Button>
              </Show>
              <Button onClick={() => open("model")}>更换模型</Button>
              <Show when={!finished()}>
                <Button onClick={cancel}>取消任务</Button>
              </Show>
            </Show>
            <Show
              when={
                t().status === "completed" &&
                (t().write_code || !!t().workspace.collection) &&
                !!t().delivery &&
                !t().workspace.merged &&
                !t().merging
              }
            >
              <Button variant="primary" onClick={() => open("merge")}>
                合入目标分支
              </Button>
            </Show>
            <Button variant="ghost" onClick={() => saveHistory(v, p.id)}>
              导出
            </Button>
            <Show when={ended(t())}>
              <Button variant="ghost" onClick={() => open("delete")}>
                删除记录
              </Button>
            </Show>
          </div>
        </div>
        <div class="tabs">
          <For each={["目标", "信件", "改动", "交付", "执行记录"]}>
            {(name) => (
              <button aria-pressed={tab() === name} onClick={() => select(name)}>
                {name}
                {name === "信件" ? " " + letters().length : ""}
              </button>
            )}
          </For>
        </div>
        <Switch>
          <Match when={tab() === "目标"}>
            <Meta task={t()} />
          </Match>
          <Match when={tab() === "信件"}>
            <div class="scroll list detail-section">
              <For each={letters()} fallback={<Empty title="还没有信件" />}>
                {(l) => (
                  <button onClick={() => v.inbox(l.id)}>
                    <span class="sub">
                      {kinds[l.kind]} · {time(l.created)}
                      {l.state === "pending" ? " · 待答复" : ""}
                    </span>
                    <strong>{l.title}</strong>
                  </button>
                )}
              </For>
            </div>
          </Match>
          <Match when={tab() === "改动"}>
            <Diff id={p.id} />
          </Match>
          <Match when={tab() === "交付"}>
            <div class="scroll detail-section">
              <For each={deliveries()} fallback={<Empty title="还没有交付" />}>
                {(d) => (
                  <article class="delivery">
                    <strong>
                      第 {d.number} 次交付　{time(d.created)}
                    </strong>
                    <p class="sub">{outcomes[d.outcome] ?? d.outcome}</p>
                    <Evidence body={d} files={d.files} />
                  </article>
                )}
              </For>
            </div>
          </Match>
          <Match when={tab() === "执行记录"}>
            <Timeline id={p.id} />
          </Match>
        </Switch>
        <Show when={(!finished() || retry()) && !t().merging}>
          <div class="detail-compose">
            <Composer
              placeholder="给任务插话，执行中的消息将在下一回合送达…"
              onSend={async (text, files) => {
                const ok = await v.act("interrupt", { id: p.id, text, files });
                if (ok) select("执行记录");
                return ok;
              }}
            />
          </div>
        </Show>
        <Show when={t().form && v.board.letters[t().form]?.state === "pending"}>
          <Button onClick={() => v.inbox(t().form)}>在收件箱回答厂商提问</Button>
        </Show>
      </section>
      <Show when={dialog() === "model"}>
        <TaskModel task={t()} close={dismiss} />
      </Show>
      <Show when={dialog() === "cancel"}>
        <ConfirmDialog
          title="取消任务？"
          confirmLabel="确认取消"
          onCancel={dismiss}
          onConfirm={() => confirm("cancel_task")}
        >
          将停止本任务和 {Math.max(0, count() - 1)} 个未结束的子任务，共 {count()}{" "}
          个。未合入的改动和分支会保留。
        </ConfirmDialog>
      </Show>
      <Show when={dialog() === "delete"}>
        <ConfirmDialog
          title="删除任务记录？"
          confirmLabel="删除记录"
          onCancel={dismiss}
          onConfirm={() => confirm("delete_history")}
        >
          将从历史中移除此任务及其子任务的记录。仓库代码、工作区和厂商会话文件保持原样。
        </ConfirmDialog>
      </Show>
      <Show when={dialog() === "merge"}>
        <ConfirmDialog
          title="合入目标分支？"
          confirmLabel="重新检查并合入"
          onCancel={dismiss}
          onConfirm={() => confirm("merge_later")}
        >
          将重新检查任务分支并合入 {t().workspace.target}。不会推送远端。
        </ConfirmDialog>
      </Show>
    </div>
  );
}

export function ArchiveView(p: { id: string }) {
  const v = useView();
  return (
    <div class="drawer-scrim">
      <section class="drawer">
        <div class="drawer-top row">
          <strong>{v.board.archives[p.id]?.title} · 只读</strong>
          <span class="space" />
          <Button onClick={() => saveHistory(v, p.id)}>导出</Button>
          <IconButton icon="close" label="关闭详情" onClick={() => v.setArchive("")} />
        </div>
        <Timeline id={p.id} />
      </section>
    </div>
  );
}
