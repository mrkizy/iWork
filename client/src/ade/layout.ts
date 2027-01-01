import type { Letter, Task } from "./model";

export const CARD = { width: 246, height: 148, dx: 304, dy: 170, pad: 38 };
export interface NodeInfo {
  task: Task;
  children: NodeInfo[];
  total: number;
  replies: number;
  done: number;
}
export interface Positioned {
  row: NodeInfo;
  x: number;
  y: number;
  folded: boolean;
}
export type Link = { x: number; y: number; endY: number };
export interface Layout {
  nodes: Positioned[];
  links: Link[];
  width: number;
  height: number;
}
export function forest(tasks: Task[], letters: Letter[]) {
  const byId = new Map<string, NodeInfo>();
  for (const task of tasks)
    byId.set(task.id, { task, children: [], total: task.usage.total, replies: 0, done: 0 });
  for (const l of letters) {
    const row = byId.get(l.task);
    if (row && l.state === "pending") row.replies++;
  }
  const rows = [...byId.values()].sort(
    (a, b) => a.task.created - b.task.created || a.task.id.localeCompare(b.task.id),
  );
  for (const row of rows) {
    const parent = byId.get(row.task.parent);
    if (parent) {
      parent.children.push(row);
      if (row.task.status === "completed") parent.done++;
    }
  }
  for (const row of rows.sort((a, b) => b.task.depth - a.task.depth)) {
    const parent = byId.get(row.task.parent);
    if (parent) parent.total += row.total;
  }
  return byId;
}

// 叶子顺序排布，父节点置于首尾孩子之间。深度最多五层。
export function layout(root: NodeInfo, folds: ReadonlyMap<string, boolean>): Layout {
  const nodes: Positioned[] = [];
  const links: Link[] = [];
  let nextY = CARD.pad;
  let width = 0;
  const visit = (row: NodeInfo, depth: number): Positioned => {
    const x = CARD.pad + depth * CARD.dx;
    const folded = folds.get(row.task.id) ?? (depth > 0 && row.task.status === "completed");
    const children = folded ? [] : row.children.map((c) => visit(c, depth + 1));
    const y = children.length ? (children[0].y + children[children.length - 1].y) / 2 : nextY;
    if (!children.length) nextY += CARD.dy;
    const node = { x, y, row, folded };
    width = Math.max(width, x + CARD.width + CARD.pad);
    nodes.push(node);
    for (const c of children)
      links.push({ x: x + CARD.width, y: y + CARD.height / 2, endY: c.y + CARD.height / 2 });
    return node;
  };
  visit(root, 0);
  return { nodes, links, width, height: nextY + CARD.pad };
}
export function ellipsisUsage(value: number) {
  return value >= 1000000
    ? (value / 1000000).toFixed(1) + "M"
    : value >= 10000
      ? (value / 1000).toFixed(1) + "k"
      : String(value);
}
export type Box = { x: number; y: number; w: number; h: number };
export function canvasBounds(layout: Layout, box: Box, zoom: number, previous?: Box): Box {
  const { dx, dy } = CARD;
  // 保留半格余量，防止缩放边界抖动。若放大后两侧合计多画了六格，重新收紧。
  if (
    previous &&
    previous.w <= box.w / zoom + 6 * dx &&
    previous.h <= box.h / zoom + 6 * dy &&
    previous.x + previous.w <= layout.width &&
    previous.y + previous.h <= layout.height &&
    previous.x <= Math.max(0, box.x / zoom - dx / 2) &&
    previous.y <= Math.max(0, box.y / zoom - dy / 2) &&
    previous.x + previous.w >= Math.min(layout.width, (box.x + box.w) / zoom + dx / 2) &&
    previous.y + previous.h >= Math.min(layout.height, (box.y + box.h) / zoom + dy / 2)
  )
    return previous;
  const x = Math.max(0, Math.floor(box.x / zoom / dx - 1) * dx);
  const y = Math.max(0, Math.floor(box.y / zoom / dy - 1) * dy);
  const right = Math.min(layout.width, Math.ceil((box.x + box.w) / zoom / dx + 1) * dx);
  const bottom = Math.min(layout.height, Math.ceil((box.y + box.h) / zoom / dy + 1) * dy);
  return { x, y, w: Math.max(0, right - x), h: Math.max(0, bottom - y) };
}
export function visible(layout: Layout, box: Box, zoom?: number) {
  const { x, y, w, h } = zoom === undefined ? box : canvasBounds(layout, box, zoom);
  return layout.nodes.filter(
    (n) => n.x + CARD.width >= x && n.x <= x + w && n.y + CARD.height >= y && n.y <= y + h,
  );
}

// 每组子节点共享一条纵线，长度裁到渲染范围。父节点远在屏幕外时仍能看出连线方向。
// layout 按父节点分组输出 links，同一个父节点的连接依次相邻。
export function connectors(links: Link[], box: Box) {
  const half = (CARD.dx - CARD.width) / 2;
  const bottom = box.y + box.h;
  const segments: string[] = [];
  for (let i = 0; i < links.length; ) {
    const first = links[i];
    const { x, y } = first;
    const mid = x + half;
    let last = i;
    while (last + 1 < links.length && links[last + 1].x === x && links[last + 1].y === y) last++;
    const low = Math.max(box.y, first.endY);
    const high = Math.min(bottom, links[last].endY);
    if (x <= box.x + box.w && x + 2 * half >= box.x && low <= high) {
      if (low < high) segments.push("M" + mid + "," + low + "V" + high);
      if (y >= box.y && y <= bottom) segments.push("M" + x + "," + y + "H" + mid);
      for (let j = i; j <= last; j++) {
        const end = links[j].endY;
        if (end >= box.y && end <= bottom) segments.push("M" + mid + "," + end + "h" + half);
      }
    }
    i = last + 1;
  }
  return segments.join("");
}
