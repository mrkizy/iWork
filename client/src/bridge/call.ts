// WebView 统一出口。原始载荷和通道均经 Tauri 自身的 IPC。
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { create, fromBinary, toBinary } from "@bufbuild/protobuf";
import { AdePastedFileSchema, AdeViewPatchSchema, type AdeViewPatch } from "../gen/iwork/v1/ade_pb";
import type { FileRef } from "../ade/model";

type Command = "attach" | "upload" | "ui_intent";
type Args = Record<string, unknown>;
export type Drop = { directory?: string; files?: FileRef[]; incoming?: Promise<FileRef[]> };
type NativeDrop =
  | { begin: string }
  | { batch: string; files?: FileRef[]; message?: string }
  | Pick<Drop, "directory" | "files">;
function native(command: Command, body: Args | Uint8Array): Promise<unknown> {
  return invoke(command, body);
}
function bytes(value: unknown) {
  if (value instanceof ArrayBuffer) return new Uint8Array(value);
  if (value instanceof Uint8Array) return value;
  if (Array.isArray(value)) return new Uint8Array(value as number[]);
  throw new Error("收到无法解析的本机回包");
}
const utf8 = new TextDecoder();
export function json<T>(data: Uint8Array): T {
  return JSON.parse(utf8.decode(data)) as T;
}
export interface Transport {
  call<T>(action: string, op: string, args?: Args): Promise<T>;
  file(ref: FileRef): Promise<Uint8Array>;
  upload(bytes: Uint8Array, name: string): Promise<FileRef>;
  attach(
    onFrame: (patch: AdeViewPatch) => void,
    onFocus: () => void,
    onDrop: (d: Drop) => void,
    error: (e: unknown) => void,
  ): Promise<() => void>;
}
export const transport: Transport = {
  async call(action, op, args = {}) {
    return json(bytes(await native("ui_intent", { action, op, args })));
  },
  async file(ref) {
    return bytes(
      await native("ui_intent", { action: "query", op: "file", args: { keyword: JSON.stringify(ref) } }),
    );
  },
  async upload(data, name) {
    const file = create(AdePastedFileSchema, { name, data });
    return (await native("upload", toBinary(AdePastedFileSchema, file))) as FileRef;
  },
  async attach(onFrame, onFocus, onDrop, error) {
    let active = true;
    const batches = new Map<string, (files: FileRef[]) => void>();
    function dropped(payload: NativeDrop) {
      if (!active) return;
      if ("begin" in payload) {
        if (!batches.has(payload.begin))
          onDrop({ incoming: new Promise<FileRef[]>((resolve) => batches.set(payload.begin, resolve)) });
      } else if ("batch" in payload) {
        const finish = batches.get(payload.batch);
        if (!finish) return;
        batches.delete(payload.batch);
        finish(payload.files ?? []);
        if (payload.message) error(payload.message);
      } else {
        onDrop(payload);
      }
    }
    const registrations = await Promise.allSettled([
      listen("focus-idea", () => {
        if (active) onFocus();
      }),
      listen<string>("native-error", (e) => {
        if (active) error(e.payload);
      }),
      listen<NativeDrop>("dropped", (e) => dropped(e.payload)),
    ]);
    // Tauri 的移除函数可能异步返回，先同步停用回调，避免重试时收到上一次的桌面事件。
    const detach = () => {
      if (!active) return;
      active = false;
      for (const finish of batches.values()) finish([]);
      batches.clear();
      for (const registered of registrations) {
        if (registered.status === "fulfilled") void remove(registered.value);
      }
    };
    async function remove(off: () => void) {
      try {
        await off();
      } catch (e) {
        error(e);
      }
    }
    try {
      for (const registered of registrations) {
        if (registered.status === "rejected") throw registered.reason;
      }
      const events = new Channel<unknown>();
      events.onmessage = (data) => {
        if (!active) return;
        try {
          onFrame(fromBinary(AdeViewPatchSchema, bytes(data)));
        } catch (e) {
          error(e);
        }
      };
      await native("attach", { events });
      return detach;
    } catch (e) {
      detach();
      throw e;
    }
  },
};
