import { batch, For, Show, createEffect, createMemo, createSignal, on, onCleanup, onMount } from "solid-js";
import { Button, IconButton } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { useView } from "./controller";
import { Empty, ProjectSelect, StatusPill, Title } from "./Common";
import { TaskForm, type TaskSeed } from "./TaskForm";
import { Detail, ArchiveView } from "./Detail";
import {
  CARD,
  ellipsisUsage,
  forest,
  layout,
  canvasBounds,
  connectors,
  visible,
  type NodeInfo,
  type Positioned,
} from "./layout";
import { time, units, visibleStatus, type Task } from "./model";
import "./tree.css";

export function Tree() {
  const v = useView();
  const [status, filter] = createSignal("");
  const [seed, create] = createSignal<TaskSeed>();
  const [query, search] = createSignal("");
  const [found, results] = createSignal<string[]>([]);
  const [history, toggle] = createSignal(false);
  const tasks = createMemo(() => Object.values(v.board.tasks));
  const stats = createMemo(() => forest(tasks(), Object.values(v.board.letters)));
  const allRoots = createMemo(() =>
    tasks()
      .filter((t) => !t.parent && !v.board.projects[t.project]?.removed)
      .sort((a, b) => b.created - a.created || b.id.localeCompare(a.id)),
  );
  const filtered = createMemo(() =>
    allRoots().filter((t) => {
      if (v.project() && t.project !== v.project()) return false;
      const s = status();
      if (!s) return true;
      const state = visibleStatus(t, v.board.letters);
      if (s === "reply") return state === "blocked" && t.wait !== "children";
      if (s === "children") return t.wait === "children";
      if (s === "active") return ["active", "validating"].includes(state);
      if (s === "cancelled") return ["cancelled", "cancelling"].includes(state);
      return state === s;
    }),
  );
  const root = createMemo(() => filtered().find((t) => t.id === v.root()) ?? filtered()[0]);
  const matches = createMemo(() => tasks().filter((t) => found().includes(t.id)));
  const archives = createMemo(() =>
    Object.values(v.board.archives).filter(
      (a) => !query().trim() || found().includes(a.id) || a.title.includes(query()),
    ),
  );
  createEffect(
    on(query, (q) => {
      if (!q.trim()) {
        results([]);
        return;
      }
      let live = true;
      const timer = setTimeout(() => {
        void v
          .query<string[]>("search", { keyword: q.trim() })
          .then((ids) => {
            if (live) results(ids);
          })
          .catch(v.message);
      }, 130);
      onCleanup(() => {
        live = false;
        clearTimeout(timer);
      });
    }),
  );
  createEffect(
    on(
      v.target,
      (id) => {
        if (id) {
          filter("");
          toggle(false);
          search("");
        }
      },
      { defer: true },
    ),
  );
  function locate(t: Task) {
    search("");
    filter("");
    toggle(false);
    v.tree(t.id);
  }
  const newTask = () => {
    if (!v.projects().length) {
      v.projectPage();
      return;
    }
    create({});
  };
  return (
    <div class="page tree">
      <Title title="任务树" detail={allRoots().length + " 个根任务"}>
        <Button
          onClick={() => {
            toggle(!history());
            search("");
          }}
        >
          <Icon name="history" />
          {history() ? "返回任务" : "历史"}
        </Button>
        <Button variant="primary" onClick={newTask}>
          <Icon name="plus" />
          新建任务
        </Button>
      </Title>
      <div class="split">
        <aside class="list-panel">
          <div class="list-controls">
            <div class="search">
              <Icon name="search" />
              <input
                class="iw-input"
                type="search"
                placeholder="搜索任务和执行记录"
                aria-label="搜索任务和执行记录"
                value={query()}
                onInput={(e) => search(e.currentTarget.value)}
              />
            </div>
            <Show when={!query() && !history()}>
              <ProjectSelect
                empty="所有项目"
                value={v.project()}
                set={(id) => {
                  v.selectProject(id);
                  v.selectRoot("");
                }}
              />
              <select
                class="iw-select"
                value={status()}
                aria-label="按状态筛选"
                onChange={(e) => filter(e.currentTarget.value)}
              >
                <option value="">所有状态</option>
                <option value="queued">排队中</option>
                <option value="active">执行中</option>
                <option value="reply">等你答复</option>
                <option value="children">等子任务</option>
                <option value="review_ready">待验收</option>
                <option value="failed">出错</option>
                <option value="completed">已完成</option>
                <option value="cancelled">已取消</option>
              </select>
            </Show>
          </div>
          <div class="scroll list" aria-label="根任务列表">
            <For
              each={query() ? matches() : history() ? tasks().slice().reverse() : filtered()}
              fallback={<div class="list-empty">没有符合条件的任务</div>}
            >
              {(t) => (
                <button
                  classList={{ selected: t.id === root()?.id }}
                  onClick={() => (query() ? locate(t) : history() ? v.tree(t.id, true) : v.tree(t.id))}
                >
                  <span class="row">
                    <StatusPill task={t} />
                    <span class="space" />
                    <time>{time(t.created)}</time>
                  </span>
                  <strong>{t.title}</strong>
                  <span class="sub clipped">
                    {v.projectName(t.project)} · {v.providerName(t.vendor)}
                  </span>
                </button>
              )}
            </For>
            <Show when={(history() || query()) && archives().length}>
              <div class="list-empty">旧版只读记录</div>
              <For each={archives()}>
                {(a) => (
                  <button onClick={() => v.setArchive(a.id)}>
                    <strong>{a.title}</strong>
                    <time>{time(a.at)}</time>
                  </button>
                )}
              </For>
            </Show>
          </div>
        </aside>
        <Show
          when={root()?.id}
          keyed
          fallback={
            <Empty title="这里还没有任务">
              <p>在总入口说出想法，或自己新建任务。</p>
              <Button onClick={newTask}>新建任务</Button>
            </Empty>
          }
        >
          {(id) => <Canvas root={stats().get(id)!} nodes={stats()} />}
        </Show>
        <Show when={v.detail() && v.board.tasks[v.detail()]?.id} keyed>
          {(id) => <Detail id={id} create={(s) => create(s)} />}
        </Show>
        <Show when={v.activeArchive()} keyed>
          {(id) => <ArchiveView id={id} />}
        </Show>
      </div>
      <Show when={seed()} keyed>
        {(s) => <TaskForm seed={s} close={() => create()} />}
      </Show>
    </div>
  );
}

function Canvas(p: { root: NodeInfo; nodes: Map<string, NodeInfo> }) {
  const v = useView();
  const [folds, fold] = createSignal(new Map<string, boolean>());
  const [zoom, scale] = createSignal(1);
  const [box, measure] = createSignal({ x: 0, y: 0, w: 880, h: 680 });
  const scene = createMemo(() => layout(p.root, folds()));
  const bounds = createMemo(() => canvasBounds(scene(), box(), zoom()), undefined, {
    equals: (a, b) => !!a && a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h,
  });
  const path = createMemo(() => connectors(scene().links, bounds()));
  const positions = createMemo(() => new Map(scene().nodes.map((n) => [n.row.task.id, n])));
  const items = createMemo(() => visible(scene(), bounds()).map((n) => n.row.task.id));
  let area!: HTMLDivElement;
  let frame = 0;
  function readViewport() {
    const { scrollLeft: x, scrollTop: y, clientWidth: w, clientHeight: h } = area;
    measure((b) => (b.x === x && b.y === y && b.w === w && b.h === h ? b : { x, y, w, h }));
  }
  function refresh() {
    if (!frame)
      frame = requestAnimationFrame(() => {
        frame = 0;
        readViewport();
      });
  }
  const [marked, highlight] = createSignal("");
  function center(id: string) {
    const row = positions().get(id);
    if (!area || !row) return;
    area.scrollLeft = Math.max(0, (row.x + CARD.width / 2) * zoom() - area.clientWidth / 2);
    area.scrollTop = Math.max(0, (row.y + CARD.height / 2) * zoom() - area.clientHeight / 2);
    readViewport();
  }
  function locate(id: string) {
    const map = new Map(folds());
    let t = p.nodes.get(id)?.task;
    if (!t || t.root !== p.root.task.id) {
      id = p.root.task.id;
      t = p.root.task;
    }
    while (t?.parent) {
      map.set(t.parent, false);
      t = p.nodes.get(t.parent)?.task;
    }
    fold(map);
    highlight(id);
    queueMicrotask(() => center(id));
  }
  createEffect(on(v.target, (id) => locate(id)));
  onMount(() => {
    const observer = new ResizeObserver(refresh);
    observer.observe(area);
    refresh();
    onCleanup(() => {
      cancelAnimationFrame(frame);
      observer.disconnect();
    });
  });
  function change(value: number, x = area.clientWidth / 2, y = area.clientHeight / 2) {
    const was = zoom(),
      next = Math.max(0.25, Math.min(2, Math.round(value * 100) / 100));
    if (next === was) return;
    const w = area.clientWidth,
      h = area.clientHeight;
    const targetX = Math.max(0, Math.min(scene().width * next - w, ((area.scrollLeft + x) * next) / was - x));
    const targetY = Math.max(0, Math.min(scene().height * next - h, ((area.scrollTop + y) * next) / was - y));
    batch(() => {
      scale(next);
      measure({ x: targetX, y: targetY, w, h });
    });
    area.scrollLeft = targetX;
    area.scrollTop = targetY;
  }
  let drag: { x: number; y: number; left: number; top: number } | undefined;
  return (
    <section class="canvas-wrap">
      <div
        class="canvas"
        ref={area}
        role="region"
        aria-label="任务树画布"
        onScroll={refresh}
        onPointerDown={(e) => {
          if ((e.target as Element).closest("button") || e.button !== 0) return;
          drag = { x: e.clientX, y: e.clientY, left: area.scrollLeft, top: area.scrollTop };
          area.setPointerCapture(e.pointerId);
        }}
        onPointerMove={(e) => {
          if (drag) {
            area.scrollLeft = drag.left + drag.x - e.clientX;
            area.scrollTop = drag.top + drag.y - e.clientY;
          }
        }}
        onLostPointerCapture={() => {
          drag = undefined;
        }}
        onWheel={(e) => {
          if (e.ctrlKey || e.metaKey) {
            e.preventDefault();
            const r = area.getBoundingClientRect();
            change(zoom() * Math.exp(-e.deltaY * 0.008), e.clientX - r.left, e.clientY - r.top);
          }
        }}
      >
        <div
          class="extent"
          style={{ width: scene().width * zoom() + "px", height: scene().height * zoom() + "px" }}
        >
          <div
            class="scene"
            style={{
              left: bounds().x * zoom() + "px",
              top: bounds().y * zoom() + "px",
              width: bounds().w + "px",
              height: bounds().h + "px",
              transform: `scale(${zoom()})`,
            }}
          >
            <svg
              class="links"
              width={bounds().w}
              height={bounds().h}
              viewBox={[bounds().x, bounds().y, bounds().w, bounds().h].join(" ")}
            >
              <path d={path()} />
            </svg>
            <For each={items()}>
              {(id) => {
                // 更新文字或统计时保留原按钮。仅离开渲染区域的节点才卸载。
                const n = createMemo<Positioned>((last) => positions().get(id) ?? last, positions().get(id)!);
                const row = () => n().row;
                const task = () => row().task;
                return (
                  <div
                    class="tree-card"
                    classList={{ marked: id === marked() }}
                    style={{
                      transform: `translate(${n().x - bounds().x}px,${n().y - bounds().y}px)`,
                      width: CARD.width + "px",
                      height: CARD.height + "px",
                    }}
                  >
                    <button
                      class="tree-node"
                      aria-label={task().title}
                      onClick={() => {
                        highlight(id);
                        v.openDetail(id);
                      }}
                    >
                      <span class="row">
                        <StatusPill task={task()} />
                        <span class="space" />
                        <span class="sub clipped">{v.providerName(task().vendor)}</span>
                      </span>
                      <strong title={task().title}>{task().title}</strong>
                      <span class="sub clipped">
                        {v.projectName(task().project)}
                        {task().project !== p.root.task.project ? " · 跨项目" : ""}
                      </span>
                      <span class="row sub">
                        <Icon name="branch" size={13} />
                        {row().done}/{row().children.length} 子任务
                        <span classList={{ mail: true, waiting: !!row().replies }}>
                          <Icon name="mail" size={13} />
                          {row().replies} 待答复
                        </span>
                      </span>
                      <span
                        class="usage"
                        title={`自身 ${units.format(task().usage.total)} · 含子任务 ${units.format(row().total)} tokens`}
                      >
                        自身 {ellipsisUsage(task().usage.total)} · 合计 {ellipsisUsage(row().total)} tokens
                      </span>
                    </button>
                    <Show when={row().children.length}>
                      <button
                        class="fold"
                        aria-label={n().folded ? "展开子任务" : "折叠子任务"}
                        aria-expanded={!n().folded}
                        onClick={() => fold(new Map(folds()).set(id, !n().folded))}
                      >
                        <Icon name={n().folded ? "plus" : "minus"} size={15} />
                      </button>
                    </Show>
                  </div>
                );
              }}
            </For>
          </div>
        </div>
      </div>
      <div class="zoom">
        <IconButton label="缩小" icon="minus" onClick={() => change(zoom() - 0.1)} />
        <button title="恢复原始大小" onClick={() => change(1)}>
          {Math.round(zoom() * 100)}%
        </button>
        <IconButton label="放大" icon="plus" onClick={() => change(zoom() + 0.1)} />
        <IconButton label="定位根任务" icon="focus" onClick={() => locate(p.root.task.id)} />
      </div>
    </section>
  );
}
