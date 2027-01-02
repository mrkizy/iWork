import { batch, createContext, createMemo, createSignal, onCleanup, useContext } from "solid-js";
import { createStore, produce, reconcile } from "solid-js/store";
import { json, type Drop, type Transport } from "../bridge/call";
import type { AdeViewPatch } from "../gen/iwork/v1/ade_pb";
import { createInputs } from "./inputs";
import {
  blank,
  errorText,
  sortedProjects,
  type Board,
  type Message,
  type Page,
  type Table,
  type Task,
} from "./model";

type Args = Record<string, unknown>;
type Cmd = { seq: number; replayed: boolean };
export type View = ReturnType<typeof createView>;
export const Context = createContext<View>();
export const useView = () => useContext(Context)!;

export function createView(io: Transport, notify: (s: string) => void) {
  const [board, set] = createStore<Board>(blank());
  const inputs = createInputs(board);
  const [page, show] = createSignal<Page>("home");
  const [diagnostic, setDiagnostic] = createSignal("");
  const [generation, reloaded] = createSignal(0);
  const [ready, setReady] = createSignal(false);
  const [root, selectRoot] = createSignal("");
  const [detail, openDetail] = createSignal("");
  const [currentLetter, selectLetter] = createSignal("");
  const [project, selectProject] = createSignal("");
  const [activeArchive, setArchive] = createSignal("");
  const [quickInput, requestInput] = createSignal(0);
  // 客户端内保留总入口的选择。业务默认值由后台解释。
  const [ideaChoice, chooseIdea] = createSignal({ vendor: "", model: "" });
  const [dropped, drop] = createSignal<Drop>({});
  const [cloneStatus, setCloneStatus] = createSignal("");
  // 未封存的正文属于各自的会话，不能因用户离开页面而截断。
  type StreamRow = Message & { sealedAt: number; frameSeq: bigint };
  const [streams, setStreams] = createStore<Table<Table<StreamRow>>>({});
  const timeline = (task: string): Table<StreamRow> => streams[task] ?? {};
  const readers = new Map<string, number>();
  let sealOrder = 0;
  function prune(task: string, remove: (id: string) => boolean) {
    if (!streams[task]) return;
    setStreams(
      produce((all) => {
        const rows = all[task];
        for (const id of Object.keys(rows)) if (remove(id)) delete rows[id];
        if (!Object.keys(rows).length) delete all[task];
      }),
    );
  }
  // 只有执行记录页需要在历史查询之外暂存已落盘的正文。切到其他标签就释放。
  function watchTimeline(task: string) {
    readers.set(task, (readers.get(task) ?? 0) + 1);
    onCleanup(() => {
      const count = readers.get(task)! - 1;
      if (count) {
        readers.set(task, count);
        return;
      }
      readers.delete(task);
      prune(task, (key) => streams[task][key].sealedAt > 0);
    });
  }
  const pending = createMemo(() => Object.values(board.letters).filter((l) => l.state === "pending").length);
  const projects = createMemo(() => sortedProjects(board));
  const projectName = (id: string) => board.projects[id]?.name ?? "未登记项目";
  const providerName = (id: string) => board.providers[id]?.name ?? (id || "—");
  const message = (e: unknown) => notify(errorText(e));
  function navigate(next: Page) {
    batch(() => {
      show(next);
      openDetail("");
      setArchive("");
    });
  }
  function tree(task: string, open = false) {
    const t = board.tasks[task];
    if (!t) return message("这条任务已不在历史中");
    batch(() => {
      navigate("tree");
      selectRoot(t.root);
      selectProject("");
      openDetail(open ? task : "");
      focusNode(task);
    });
  }
  const [target, focusNode] = createSignal("", { equals: false });
  function inbox(id: string) {
    batch(() => {
      navigate("inbox");
      selectLetter(id);
    });
  }
  function projectPage(id = "") {
    batch(() => {
      navigate("projects");
      selectProject(id);
    });
  }
  function focus() {
    batch(() => {
      navigate("home");
      requestInput((v) => v + 1);
    });
  }
  function patch(p: AdeViewPatch) {
    batch(() => {
      if (p.diagnostic) {
        setDiagnostic(p.diagnostic);
        setReady(false);
        return;
      }
      if (p.snapshotJson.length) {
        set(reconcile(json<Board>(p.snapshotJson)));
        inputs.prune();
        setStreams(reconcile({}));
        setReady(true);
        setDiagnostic("");
        reloaded((n) => n + 1);
      }
      for (const change of p.changes) {
        const key = change.collection,
          id = change.id;
        if (key === "records") {
          const r = json<{ task: string; message: Message }>(change.valueJson);
          if (readers.has(r.task)) {
            if (!streams[r.task]) setStreams(r.task, {});
            setStreams(r.task, r.message.id, { ...r.message, sealedAt: ++sealOrder, frameSeq: p.seq });
          } else if (streams[r.task]?.[r.message.id]) {
            // 总入口从 ideas 读取封存正文，未打开的任务由历史查询提供。
            prune(r.task, (id) => id === r.message.id);
          }
          continue;
        }
        if (key === "settings") {
          set("settings", reconcile(json<Board["settings"]>(change.valueJson)));
          continue;
        }
        if (key === "reception") {
          set("reception", reconcile(json<Board["reception"]>(change.valueJson)));
          continue;
        }
        if (!["projects", "providers", "tasks", "letters", "deliveries", "ideas", "archives"].includes(key))
          continue;
        set(
          produce((s) => {
            const table = s[key as keyof Board] as unknown as Table<unknown>;
            if (change.removed) delete table[id];
            else table[id] = json(change.valueJson);
          }),
        );
        if (key === "tasks") inputs.pruneTask(id);
        if (key === "letters") inputs.pruneLetter(id);
        if (change.removed && (key === "tasks" || key === "ideas")) {
          prune(id, () => true);
          if (detail() === id) openDetail("");
        }
      }
      for (const d of p.deltas) {
        if (d.role === "diagnostic") {
          notify(d.text);
          continue;
        }
        if (d.role === "clone") {
          setCloneStatus(d.text);
          continue;
        }
        if (!d.messageId || (!board.tasks[d.task] && !(board.ideas[d.task] && d.role === "agent"))) continue;
        if (!streams[d.task]) setStreams(d.task, {});
        if (!streams[d.task][d.messageId])
          setStreams(d.task, d.messageId, {
            id: d.messageId,
            sealedAt: 0,
            frameSeq: 0n,
            role: d.role,
            text: "",
            files: [],
            at: Date.now(),
          });
        setStreams(d.task, d.messageId, "text", (s) => s + d.text);
      }
    });
  }
  const cmd = (op: string, args: Args = {}) => io.call<Cmd>("command", op, args);
  const query = <T>(op: string, args: Args = {}) => io.call<T>("query", op, args);
  async function act(op: string, args: Args = {}, note?: string) {
    try {
      await cmd(op, args);
      if (note) notify(note);
      return true;
    } catch (e) {
      message(e);
      return false;
    }
  }
  const openLink = (url: string) => {
    void io.call("open", "link", { url }).catch(message);
  };
  const providerFor = (t: Task) => board.providers[t.vendor];
  return {
    board,
    inputs,
    page,
    navigate,
    projects,
    project,
    projectPage,
    projectName,
    selectProject,
    pending,
    providerName,
    providerFor,
    ideaChoice,
    chooseIdea,
    generation,
    ready,
    diagnostic,
    root,
    selectRoot,
    detail,
    openDetail,
    tree,
    target,
    currentLetter,
    selectLetter,
    inbox,
    focus,
    quickInput,
    dropped,
    drop,
    cloneStatus,
    setCloneStatus,
    timeline,
    watchTimeline,
    activeArchive,
    setArchive,
    notify,
    message,
    openLink,
    patch,
    cmd,
    act,
    query,
    io,
  };
}
