import { beforeEach, expect, it, vi } from "vitest";
import { transport } from "./call";

const ipc = vi.hoisted(() => ({
  invoke: vi.fn(),
  listen: vi.fn(),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: ipc.invoke, Channel: class {} }));
vi.mock("@tauri-apps/api/event", () => ({ listen: ipc.listen }));

type Handler = (event: { payload: unknown }) => void;
const callbacks: Record<string, Handler[]> = {};
const removed: ReturnType<typeof vi.fn>[] = [];

beforeEach(() => {
  vi.resetAllMocks();
  for (const key in callbacks) delete callbacks[key];
  removed.length = 0;
  ipc.listen.mockImplementation(async (event: string, handle: Handler) => {
    (callbacks[event] ??= []).push(handle);
    const remove = vi.fn();
    removed.push(remove);
    return remove;
  });
});

it("FR12 A-2 O-8：连接失败后重试，一次拖入和一次唤起只触达新订阅", async () => {
  const [frame, focus, drop, error] = [vi.fn(), vi.fn(), vi.fn(), vi.fn()];
  ipc.invoke.mockRejectedValueOnce(new Error("连接失败"));
  await expect(transport.attach(frame, focus, drop, error)).rejects.toThrow("连接失败");
  expect(removed).toHaveLength(3);
  for (const remove of removed) expect(remove).toHaveBeenCalledTimes(1);
  const off = await transport.attach(frame, focus, drop, error);
  const fire = () => {
    for (const handle of callbacks.dropped) handle({ payload: { files: [{ name: "文档" }] } });
    for (const handle of callbacks["focus-idea"]) handle({ payload: {} });
    for (const handle of callbacks["native-error"]) handle({ payload: "提示" });
  };
  fire();
  expect(drop).toHaveBeenCalledExactlyOnceWith({ files: [{ name: "文档" }] });
  expect(focus).toHaveBeenCalledTimes(1);
  expect(error).toHaveBeenCalledExactlyOnceWith("提示");
  const stale = ipc.invoke.mock.calls[0][1].events;
  stale.onmessage([]);
  expect(frame).not.toHaveBeenCalled();
  off();
  off();
  fire();
  ipc.invoke.mock.calls[1][1].events.onmessage([]);
  expect(frame).not.toHaveBeenCalled();
  expect(drop).toHaveBeenCalledTimes(1);
  expect(focus).toHaveBeenCalledTimes(1);
  expect(error).toHaveBeenCalledTimes(1);
  expect(removed).toHaveLength(6);
  for (const remove of removed) expect(remove).toHaveBeenCalledTimes(1);
});

it("FR12：部分注册失败，晚到的成功监听也清理，不调用挂接命令", async () => {
  let finish!: (remove: () => void) => void;
  const release = vi.fn();
  ipc.listen
    .mockRejectedValueOnce(new Error("唤起注册失败"))
    .mockImplementationOnce(() => new Promise((resolve) => (finish = resolve)));
  const result = transport.attach(vi.fn(), vi.fn(), vi.fn(), vi.fn());
  const check = expect(result).rejects.toThrow("唤起注册失败");
  await Promise.resolve();
  finish(release);
  await check;
  expect(release).toHaveBeenCalledTimes(1);
  expect(removed[0]).toHaveBeenCalledTimes(1);
  expect(ipc.invoke).not.toHaveBeenCalled();
});

it("FR12：撤回监听时有同步和异步错误，仍尝试每项并上报", async () => {
  const error = vi.fn();
  const off = await transport.attach(vi.fn(), vi.fn(), vi.fn(), error);
  removed[0].mockImplementationOnce(() => {
    throw new Error("移除错误");
  });
  removed[1].mockRejectedValueOnce(new Error("撤回失败"));
  off();
  await vi.waitFor(() => expect(error).toHaveBeenCalledTimes(2));
  for (const remove of removed) expect(remove).toHaveBeenCalledTimes(1);
});
