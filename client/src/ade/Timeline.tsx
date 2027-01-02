import { batch, createEffect, createMemo, createSignal, on, onCleanup, Show } from "solid-js";
import { Button } from "../ui/Button";
import { VirtualRows } from "../ui/VirtualRows";
import { useView } from "./controller";
import { Empty, TimelineRow } from "./Common";
import { HistoryIndex } from "./history";
import type { History } from "./model";

const WINDOW = 48;
const MARGIN = 8;

// 只给当前视口和两侧的缓冲行创建 Markdown 节点。向前翻页时使用消息编号保留锚点。
export function Timeline(p: { id: string }) {
  const v = useView();
  createEffect(on(() => p.id, v.watchTimeline));
  const [history, setHistory] = createSignal(new HistoryIndex(), { equals: false });
  const [center, setCenter] = createSignal("");
  const [more, setMore] = createSignal(false);
  const [busy, work] = createSignal(false);
  const [failed, setFailed] = createSignal(false);
  // VirtualRows 在动画帧中读取该值。在组件内部拥有依赖，避免 JSX 在回调里临时创建计算。
  const canPage = createMemo(() => more() && !failed());
  const [before, setBefore] = createSignal(0);
  let request = 0;

  const live = createMemo(() => {
    const rows = v.timeline(p.id);
    const loaded = history();
    // 查询期间订阅可能跑过整页。比本页最早一行更早封存的记录，只能经向前翻页显示。
    const first = loaded.idAt(0);
    const boundary = first ? rows[first]?.sealedAt : 0;
    const cursor = before();
    const keys = Object.keys(rows).filter((id) => {
      if (loaded.ordinal(id) !== undefined) return false;
      const row = rows[id];
      if (!row.sealedAt) return true;
      if (boundary) return row.sealedAt > boundary;
      // 查询也可能领先。若整批事件还未到达页首，就不能把其中的旧行接到页尾。
      return row.frameSeq === 0n || row.frameSeq >= cursor;
    });
    return { keys, index: new Map(keys.map((key, i) => [key, i])) };
  });
  const total = () => history().size + live().keys.length;
  const position = (id: string) => history().ordinal(id) ?? live().index.get(id);
  function message(id: string) {
    const stream = v.timeline(p.id)[id];
    if (stream?.sealedAt) return stream;
    // 历史可能先于订阅收到完整正文。流式片段只能替代同编号的未完成检查点。
    const loaded = history();
    const saved = loaded.get(id);
    return saved && !loaded.isCheckpoint(id) ? saved : stream ?? saved;
  }
  function idAt(index: number) {
    return history().idAt(index) ?? live().keys[index - history().size];
  }
  const first = createMemo(() => {
    const latest = Math.max(0, total() - WINDOW);
    const target = position(center());
    return target === undefined
      ? latest
      : Math.min(latest, Math.max(0, history().size + target - WINDOW / 2));
  });
  const keys = createMemo(() =>
    Array.from({ length: Math.min(WINDOW, total() - first()) }, (_, i) => idAt(first() + i)),
  );
  function ordinal(id: string) {
    return BigInt(position(id) ?? 0);
  }
  function seek(i: number) {
    setCenter(i >= total() - 1 ? "" : (idAt(Math.max(i, 0)) ?? ""));
  }
  function visible(a: bigint, b: bigint) {
    const top = Number(a) + history().size;
    const bottom = Number(b) + history().size;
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
      const cursor = before();
      const page = await v.query<History>("history", { id: p.id, before: cursor });
      if (ticket !== request) return;
      const next = page.items[0]?.seq ?? 0;
      if (page.more && (!next || (cursor && next >= cursor))) throw Error("读取历史时收到无效页码");
      batch(() => {
        setBefore(next);
        setHistory((rows) => {
          rows.prepend(page.items);
          return rows;
        });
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
      setBefore(0);
      work(false);
      setMore(false);
      setCenter("");
      setHistory(new HistoryIndex());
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
          renderRow={(id) => (
            <Show when={message(id)}>
              {(m) => <TimelineRow m={m()} vendor={v.board.tasks[p.id]?.vendor} />}
            </Show>
          )}
        />
      </Show>
    </>
  );
}
