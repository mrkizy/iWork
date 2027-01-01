import { createSignal } from "solid-js";
import { ended, type Board, type FileRef, type Letter, type Table } from "./model";

function input() {
  return {
    text: createSignal(""),
    files: createSignal<FileRef[]>([]),
    pending: createSignal(0),
    busy: createSignal(false),
    saving: createSignal(false),
  };
}
export type Input = ReturnType<typeof input>;

function reply(letter: Letter) {
  const defaults = Object.entries(letter.body.requestedSchema?.properties ?? {})
    .filter(([, field]) => field.default !== undefined || field.type === "boolean")
    .map(([k, field]) => [k, field.default ?? false]);
  return {
    ...input(),
    selected: createSignal<number[]>([]),
    action: createSignal(""),
    fields: createSignal<Table<unknown>>(Object.fromEntries(defaults)),
  };
}

// 每个窗口一份。只保留可编辑值和在途状态，组件、监听器和实际文件不进入缓存。
export function createInputs(board: Board) {
  const home = input();
  const tasks = new Map<string, Input>();
  const letters = new Map<string, ReturnType<typeof reply>>();
  function composer(id?: string) {
    if (!id) return home;
    const state = tasks.get(id) ?? input();
    tasks.set(id, state);
    return state;
  }
  function answer(letter: Letter) {
    if (letter.state !== "pending") return reply(letter);
    const state = letters.get(letter.id) ?? reply(letter);
    letters.set(letter.id, state);
    return state;
  }
  function pruneTask(id: string) {
    const task = board.tasks[id];
    if (!task || (ended(task) && task.status !== "failed")) tasks.delete(id);
  }
  function pruneLetter(id: string) {
    if (board.letters[id]?.state !== "pending") letters.delete(id);
  }
  function prune() {
    for (const id of tasks.keys()) pruneTask(id);
    for (const id of letters.keys()) pruneLetter(id);
  }
  return { composer, answer, pruneTask, pruneLetter, prune };
}
