import { batch, createContext, createMemo, createSignal, useContext } from "solid-js";
import { createStore, produce, reconcile } from "solid-js/store";
import { json, type Transport } from "../bridge/call";
import type { AdeViewPatch } from "../gen/iwork/v1/ade_pb";
import {
  blank,
  errorText,
  sortedProjects,
  type Board,
  type FileRef,
  type Message,
  type Page,
  type Table,
  type Task,
} from "./model";

type Args = Record<string, unknown>;
type Drop = { directory?: string; files?: FileRef[] };
type Cmd = { seq: number; replayed: boolean };
export type View = ReturnType<typeof createView>;
export const Context = createContext<View>();
export const useView = () => useContext(Context)!;

export function createView(io: Transport, notify: (s: string) => void) {
  const [board, set] = createStore<Board>(blank());
  const [page, show] = createSignal<Page>("home");
  const [diagnostic, setDiagnostic] = createSignal("");
  const [generation, reloaded] = createSignal(0);
  const [ready, setReady] = createSignal(false);
  const [root, selectRoot] = createSignal("");
  const [detail, setDetail] = createSignal("");
  const [currentLetter, selectLetter] = createSignal("");
  const [project, selectProject] = createSignal("");
  const [activeArchive, setArchive] = createSignal("");
  const [quickInput, requestInput] = createSignal(0);
  const [dropped, drop] = createSignal<Drop>({});
  const [cloneStatus, setCloneStatus] = createSignal("");
  const [timeline, setTimeline] = createStore<Table<Message & { task: string }>>({});
  const pending = createMemo(() => Object.values(board.letters).filter((l) => l.state === "pending").length);
  const projects = createMemo(() => sortedProjects(board));
  const projectName = (id: string) => board.projects[id]?.name ?? "未登记项目";
  const providerName = (id: string) => board.providers[id]?.name ?? (id || "—");
  const message = (e: unknown) => notify(errorText(e));
  function navigate(next: Page) {
    batch(() => {
      show(next);
      setDetail("");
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
      setDetail(open ? task : "");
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
        setTimeline(reconcile({}));
        setReady(true);
        setDiagnostic("");
        reloaded((n) => n + 1);
      }
      for (const change of p.changes) {
        const key = change.collection,
          id = change.id;
        if (key === "records") {
          const r = json<{ task: string; message: Message }>(change.valueJson);
          if (r.task === detail()) setTimeline(r.message.id, { ...r.message, task: r.task });
          // 总入口的已保存答复在 ideas 投影中，移除对应的临时片段。
          else if (board.ideas[r.task] && timeline[r.message.id])
            setTimeline(
              produce((rows) => {
                delete rows[r.message.id];
              }),
            );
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
        if (change.removed && key === "tasks" && detail() === id) setDetail("");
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
        if (!d.messageId || (d.task !== detail() && (!board.ideas[d.task] || d.role !== "agent"))) continue;
        if (!timeline[d.messageId])
          setTimeline(d.messageId, {
            id: d.messageId,
            task: d.task,
            role: d.role,
            text: "",
            files: [],
            at: Date.now(),
          });
        setTimeline(d.messageId, "text", (s) => s + d.text);
      }
    });
  }
  function openDetail(id: string) {
    setTimeline(reconcile({}));
    setDetail(id);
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
