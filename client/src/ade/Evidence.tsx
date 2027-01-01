import { For, Show, createMemo, createSignal } from "solid-js";
import { Button } from "../ui/Button";
import { useView } from "./controller";
import { errorText, type FileRef, type LetterBody } from "./model";
import { Files, Notice, Rich } from "./Common";

export function Changes(props: { summary?: string; diff?: FileRef | null }) {
  return (
    <div class="changes">
      <Show when={props.summary}>
        <pre>{props.summary}</pre>
      </Show>
      <Show when={props.diff && props.diff.id + ":" + props.diff.sha256} keyed>
        {(_key) => <DiffFile file={props.diff!} />}
      </Show>
    </div>
  );
}

function DiffFile(props: { file: FileRef }) {
  const v = useView();
  const [text, setText] = createSignal<string>();
  const [open, toggle] = createSignal(false);
  const [error, fail] = createSignal("");
  const [busy, load] = createSignal(false);
  async function show() {
    toggle(!open());
    if (!open() || text() !== undefined) return;
    fail("");
    load(true);
    try {
      setText(new TextDecoder().decode(await v.io.file(props.file)));
    } catch (e) {
      fail(errorText(e));
    } finally {
      load(false);
    }
  }
  return (
    <>
      <div class="row wrap">
        <Button variant="link" onClick={show} disabled={busy()}>
          {busy() ? "正在读取…" : open() ? "收起差异" : "查看完整差异"}
        </Button>
        <Files items={[props.file]} />
      </div>
      <Show when={open()}>
        <Show when={error()}>
          <Notice bad>{error()}</Notice>
        </Show>
        <Show when={text() !== undefined}>
          <DiffLines text={text()!} />
        </Show>
      </Show>
    </>
  );
}

const LINE_HEIGHT = 20;
const WINDOW_LINES = 56;

// 代码不折行。保留完整下载，页面仅创建可见行及两侧的缓冲行。
function DiffLines(props: { text: string }) {
  const lines = createMemo(() => props.text.split(/\r?\n/));
  const [start, setStart] = createSignal(0);
  const slice = createMemo(() => lines().slice(start(), start() + WINDOW_LINES));
  function move(top: number) {
    const first = Math.floor(top / LINE_HEIGHT);
    if (first >= start() + 8 && first + 26 < start() + WINDOW_LINES) return;
    setStart(Math.max(0, Math.min(first - 16, lines().length - WINDOW_LINES)));
  }
  return (
    <pre
      class="diff"
      tabindex={0}
      aria-label="完整差异"
      style={{ "--line": LINE_HEIGHT + "px" }}
      onScroll={(e) => move(e.currentTarget.scrollTop)}
    >
      <span aria-hidden="true" style={{ height: start() * LINE_HEIGHT + "px" }} />
      <For each={slice()}>
        {(line) => (
          <span classList={{ added: line.startsWith("+"), deleted: line.startsWith("-") }}>{line}</span>
        )}
      </For>
      <span
        aria-hidden="true"
        style={{ height: (lines().length - start() - slice().length) * LINE_HEIGHT + "px" }}
      />
    </pre>
  );
}

export function Evidence(p: { body: LetterBody; files?: FileRef[] }) {
  return (
    <section class="evidence">
      <Show when={p.body.failure}>
        <Notice bad>合入失败，{p.body.failure}</Notice>
      </Show>
      <h3>结论</h3>
      <Rich text={p.body.conclusion} />
      <h3>改动摘要</h3>
      <Changes summary={p.body.changes} diff={p.body.diff} />
      <Show when={p.body.revision}>
        <div class="sub path">提交　{p.body.revision}</div>
      </Show>
      <h3>检查结果</h3>
      <pre>{p.body.checks}</pre>
      <Show when={p.body.check_log}>{(file) => <Files items={[file()]} />}</Show>
      <h3>验证方法</h3>
      <Rich text={p.body.verify} />
      <h3>遗留问题</h3>
      <Rich text={p.body.remaining} />
      <Files items={p.files} preview />
    </section>
  );
}
