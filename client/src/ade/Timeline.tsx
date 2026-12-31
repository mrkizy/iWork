import { batch, createEffect, createMemo, createSignal, on, onCleanup, Show } from "solid-js";
import { Button } from "../ui/Button";
import { VirtualRows } from "../ui/VirtualRows";
import { useView } from "./controller";
import { Empty, TimelineRow } from "./Common";
import type { History, Message } from "./model";

const WINDOW = 48;
const MARGIN = 8;

// 只给当前视口和两侧的缓冲行创建 Markdown 节点。向前翻页时使用消息编号保留锚点。
export function Timeline(p: { id: string }) {
  const v = useView();
  const [history, setHistory] = createSignal<Message[]>([]);
  const [center, setCenter] = createSignal("");
  const [more, setMore] = createSignal(false);
  const [busy, work] = createSignal(false);
  const [failed, setFailed] = createSignal(false);
  // VirtualRows 在动画帧中读取该值。在组件内部拥有依赖，避免 JSX 在回调里临时创建计算。
  const canPage = createMemo(() => more() && !failed());
  let before = 0;
  let request = 0;

  const items = createMemo(() => {
    const byId = new Map(history().map((m) => [m.id, m]));
    for (const m of Object.values(v.timeline)) if (m.task === p.id) byId.set(m.id, m);
    const keys = Array.from(byId.keys());
    const index = new Map(keys.map((key, i) => [key, i]));
    return { byId, keys, index };
  });
  const total = () => items().keys.length;
  const first = createMemo(() => {
    const latest = Math.max(0, total() - WINDOW);
    const target = items().index.get(center());
    return target === undefined ? latest : Math.min(latest, Math.max(0, target - WINDOW / 2));
  });
  const keys = createMemo(() => items().keys.slice(first(), first() + WINDOW));
  // 历史行使用负序号。向前加一页不会改变旧行的测量键。
  function ordinal(id: string) {
    return BigInt((items().index.get(id) ?? 0) - history().length);
  }
  function seek(i: number) {
    setCenter(i >= total() - 1 ? "" : (items().keys[Math.max(i, 0)] ?? ""));
  }
  function visible(a: bigint, b: bigint) {
    const top = Number(a) + history().length;
    const bottom = Number(b) + history().length;
    if (bottom === total() - 1) {
      setCenter("");
      return;
    }
    if (
      (first() > 0 && top < first() + MARGIN) ||
      (first() + WINDOW < total() && bottom >= first() + WINDOW - MARGIN)
    ) {
      seek(Math.floor((top + bottom) / 2));
    }
  }

  async function load() {
    if (busy() || !v.ready()) return;
    const ticket = ++request;
    work(true);
    setFailed(false);
    try {
      const page = await v.query<History>("history", { id: p.id, before });
      if (ticket !== request) return;
      const next = page.items[0]?.seq ?? 0;
      if (page.more && (!next || (before && next >= before))) throw Error("读取历史时收到无效页码");
      before = next;
      batch(() => {
        setHistory((rows) => [...page.items.map((row) => row.message), ...rows]);
        setMore(page.more);
      });
    } catch (e) {
      if (ticket === request) {
        setFailed(true);
        v.message(e);
      }
    } finally {
      if (ticket === request) work(false);
    }
  }
  createEffect(
    on(v.generation, () => {
      request++;
      before = 0;
      work(false);
      setMore(false);
      setCenter("");
      setHistory([]);
      void load();
    }),
  );
  onCleanup(() => {
    request++;
  });

  return (
    <>
      <Show when={failed() || more()}>
        <div class="history-tools">
          <Button variant="link" disabled={busy()} onClick={load}>
            {failed() ? "重试读取" : busy() ? "正在读取…" : "加载更早记录"}
          </Button>
        </div>
      </Show>
      <Show
        when={total()}
        fallback={<Empty title={busy() ? "正在读取…" : failed() ? "无法读取记录" : "暂无执行记录"} />}
      >
        <VirtualRows
          class="scroll timeline"
          keys={keys()}
          firstIndex={first()}
          total={total()}
          ordinalOf={ordinal}
          hasOlder={canPage()}
          atTail={first() + keys().length === total()}
          onVisible={visible}
          onSeek={seek}
          onReachOldest={() => void load()}
          resetToken={v.generation()}
          renderRow={(id) => <Show when={items().byId.get(id)}>{(m) => <TimelineRow m={m()} />}</Show>}
        />
      </Show>
    </>
  );
}
