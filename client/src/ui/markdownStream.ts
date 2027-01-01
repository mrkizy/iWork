import type { Code, Root, RootContent } from "mdast";

type Fence = { marker: string; body: number; node: Code };

const stable = new Set(["paragraph", "heading", "thematicBreak", "table"]);

function codeBody(source: string, body: number) {
  return source.slice(body, source.endsWith("\n") ? -1 : undefined);
}

// 只接受解析器确认的、顶格且未闭合的围栏。缩进、换行归一化和结束行仍由 GFM 处理。
function openFence(source: string, offset: number, node: RootContent | undefined): Fence | undefined {
  if (node?.type !== "code" || node.position?.start.column !== 1) return;
  const start = offset + (node.position.start.offset ?? 0);
  const marker = source[start];
  if (marker !== "`" && marker !== "~") return;
  const body = source.indexOf("\n", start) + 1;
  if (body && node.value === codeBody(source, body)) return { marker, body, node };
}

// 围栏末行已有换行后，后续字符无法再改变闭合。缩进代码和较短的伪结束符不算。
function closedFenceEnd(source: string, block: RootContent) {
  if (block.type !== "code") return;
  const start = block.position?.start.offset;
  const end = block.position?.end.offset;
  if (start === undefined || !end || (source[end] !== "\n" && !source.startsWith("\r\n", end))) return;
  const line = source.lastIndexOf("\n", end - 1) + 1;
  if (line <= start) return;
  const open = /^(?:~{3,}|`{3,})/.exec(source.slice(start))?.[0];
  const close = /^ {0,3}(~{3,}|`{3,})[ \t]*$/.exec(source.slice(line, end))?.[1];
  if (open && close?.startsWith(open)) return end + (source[end] === "\n" ? 1 : 2);
}

// 每个挂载的消息独立持有。只给渲染器返回节点，位置属于解析器本次读入的局部文本。
export function markdownStream(parse: (source: string) => Root) {
  let previous = "";
  let nodes: RootContent[] = [];
  let offset = 0;
  let keep = 0;
  let fence: Fence | undefined;
  return (source: string): RootContent[] => {
    if (previous === source) return nodes;
    const append = source.startsWith(previous);
    if (append && fence) {
      const more = source.slice(previous.length);
      if (!more.includes(fence.marker) && !/[\r\0\t]/.test(more)) {
        previous = source;
        const node = { ...fence.node, value: codeBody(source, fence.body) };
        nodes = [...nodes.slice(0, -1), node];
        return nodes;
      }
    }
    previous = source;
    // 迟到的引用定义（含脚注）可能改变前面任意一段。改写、撤销或引用时放弃分段。
    // 解析器会剥掉开头的 BOM。若它恰在分界处，必须让解析器知道它实际位于文中。
    const whole = source.includes("]:") || source.includes("\uFEFF") || /\r(?!\n)/.test(source);
    if (!append || whole) {
      offset = 0;
      keep = 0;
    }
    const tail = source.slice(offset);
    const blocks = parse(tail).children;
    nodes = [...nodes.slice(0, keep), ...blocks];
    fence = whole ? undefined : openFence(source, offset, blocks.at(-1));
    if (whole) return nodes;
    // 普通段落等以空行结束后不可再续。末尾有缩进时留给下一块。
    const last = blocks.at(-1);
    const end = last?.position?.end.offset;
    if (end && last && stable.has(last.type)) {
      const rest = tail.slice(end);
      if (/^\r?\n[ \t]*\r?\n[ \t\r\n]*$/.test(rest)) {
        keep = nodes.length;
        offset += tail.lastIndexOf("\n") + 1;
        return nodes;
      }
    }
    // 从真正的顶层块边界切分，保留首行缩进。不能把列表、引用、HTML 或代码里的空行当成边界。
    for (let i = blocks.length; i > 0; i--) {
      const next = closedFenceEnd(tail, blocks[i - 1]);
      if (next) {
        offset += next;
        keep += i;
        break;
      }
      if (i === blocks.length) continue;
      if (!stable.has(blocks[i - 1].type)) continue;
      const pos = blocks[i].position?.start.offset;
      if (!pos) continue;
      const line = tail.lastIndexOf("\n", pos - 1) + 1;
      if (line < 2 || tail.indexOf("\n", pos) === -1) continue;
      const prior = tail.lastIndexOf("\n", line - 2) + 1;
      if (!/^[ \t\r]*$/.test(tail.slice(prior, line - 1)) || !/^[ \t]*$/.test(tail.slice(line, pos)))
        continue;
      offset += line;
      keep += i;
      break;
    }
    return nodes;
  };
}
