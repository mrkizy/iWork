// 组件测试传输只送投影与订阅增量，不反过来用命令的返回值修改界面。
import { create } from "@bufbuild/protobuf";
import { render, screen, fireEvent } from "@solidjs/testing-library";
import { vi } from "vitest";
import type { Transport } from "../bridge/call";
import { AdeViewPatchSchema, type AdeViewPatch } from "../gen/iwork/v1/ade_pb";
import { App } from "./App";
import { blank, type Letter, type Task, type Board } from "./model";

export function task(n: number, overrides: Partial<Task> = {}): Task {
  const id = "t" + n;
  return {
    id,
    parent: "",
    root: id,
    project: "p",
    depth: 1,
    title: "测试任务" + n,
    goal: "目标" + n,
    original: "保留原话",
    background: "独立背景",
    reason: "",
    write_code: true,
    prerequisites: [],
    vendor: "codex",
    model: "",
    effort: "",
    actual_model: "actual",
    workspace: {
      path: "/tmp/isolated/" + id,
      branch: "iwork/" + id,
      base: "b",
      target: "main",
      dirty_source: false,
      merged: false,
    },
    status: "active",
    wait: null,
    creator: "user",
    created: n,
    ended: null,
    priority: false,
    failures: 0,
    check_failures: 0,
    reminded: false,
    error: "",
    usage: { input: 10, output: 1, cached: 1, total: 11 },
    delivery: "",
    files: [],
    linked: "",
    migrated: false,
    form: "",
    merging: false,
    session: "s",
    ...overrides,
  };
}
export function letter(n: number, kind: Letter["kind"], body: Letter["body"] = {}): Letter {
  return {
    id: "l" + n,
    task: "t" + n,
    kind,
    body,
    title: "请决定" + n,
    files: [],
    state: kind === "notice" ? "unread" : "pending",
    answer: null,
    answered_at: null,
    created: n,
    source: "agent",
  };
}
export function sample(num = 10): Board {
  const b = blank();
  b.settings.vendor = "codex";
  b.projects.p = {
    id: "p",
    path: "/tmp/test",
    name: "样例库",
    identity: "fixed",
    vendor: "",
    model: "",
    effort: "",
    removed: false,
    pinned: false,
    missing: false,
    checks: [],
    last_active: 0,
  };
  b.providers.codex = {
    id: "codex",
    name: "Codex",
    available: true,
    reason: "",
    version: "0.180.0",
    models: ["actual"],
    model: "actual",
    efforts: ["low"],
    quota: "",
    images: true,
  };
  b.providers.claude = {
    ...b.providers.codex,
    id: "claude",
    name: "Claude Code",
    available: false,
    reason: "请先登录",
    models: [],
    model: "",
  };
  for (let i = 1; i <= num; i++) {
    const t = task(i);
    b.tasks[t.id] = t;
  }
  return b;
}
export const encode = (value: unknown) => new TextEncoder().encode(JSON.stringify(value));
export function display(b: Board = sample()) {
  let patch!: (data: AdeViewPatch) => void;
  let focus!: () => void;
  let drop!: Parameters<Transport["attach"]>[2];
  const call = vi.fn(
    async (_action: string, op: string, _args?: Record<string, unknown>): Promise<unknown> => {
      if (op === "history") return { items: [], more: false };
      if (op === "search" || op === "project_files") return [];
      return { seq: 5, replayed: false };
    },
  );
  const io: Transport = {
    call: call as Transport["call"],
    attach: async (fn, f, d) => {
      patch = fn;
      focus = f;
      drop = d;
      fn(create(AdeViewPatchSchema, { seq: 1n, snapshotJson: encode(b) }));
      return () => {};
    },
    upload: async () => {
      throw Error("未提供上传结果");
    },
    file: async () => new Uint8Array(),
  };
  const view = render(() => <App io={io} />);
  function change(collection: string, id: string, value?: unknown) {
    patch(
      create(AdeViewPatchSchema, {
        seq: 2n,
        changes: [{ collection, id, removed: value === undefined, valueJson: encode(value ?? null) }],
      }),
    );
  }
  return { view, io, call, change, focus, drop, patch };
}
export const click = (name: string | RegExp) => fireEvent.click(screen.getByRole("button", { name }));
