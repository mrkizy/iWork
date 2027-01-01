// Isolated test world. Read only the rendered public response in the chosen task.
// Never collect the text of the response, the prompt, or a tool invocation.
const key = "__iworkVisibleText";
if (step.op === "stream-end") {
  const source = globalThis[key];
  if (!source) throw Error("没有正在进行的测量");
  source.disconnect();
  delete globalThis[key];
  return JSON.parse(JSON.stringify(source.result));
}
if (globalThis[key]) throw Error("前一次流式测量还未结束");
const tokens = step.markers;
if (!Array.isArray(tokens) || tokens.length === 0 || tokens.length > 120 ||
    new Set(tokens).size !== tokens.length ||
    tokens.some(t => typeof t !== "string" || !/^[A-Z0-9_-]{6,40}$/.test(t))) {
  throw Error("需要一组不重复的公开测试标记");
}
const panel = document.querySelector(".drawer");
if (!panel || !panel.getClientRects().length || document.hidden) throw Error("请先打开可见的任务详情");
const result = {start:Date.now(), markers:tokens, frames:[], hidden:0, interrupted:false};
const pending = new Set(tokens);
const inflight = new Set();
let stopped = false;
const visible = marker => {
  if (stopped || document.hidden || !panel.isConnected) return null;
  for (const row of panel.querySelectorAll('.timeline-row[data-role="agent"]')) {
    if (!row.textContent.includes(marker)) continue;
    const walker = document.createTreeWalker(row, NodeFilter.SHOW_TEXT);
    let node;
    while ((node = walker.nextNode())) {
      const start = node.data.indexOf(marker);
      if (start === -1) continue;
      const range = document.createRange();
      range.setStart(node, start);
      range.setEnd(node, start + marker.length);
      const rects = [...range.getClientRects()];
      if (!rects.length) continue;
      const all = rects.every(r => {
        const y = r.top + r.height / 2;
        return r.width > 0 && r.height > 0 && r.left >= 0 && r.right <= innerWidth &&
          r.top >= 0 && r.bottom <= innerHeight &&
          [r.left + 1, r.left + r.width/2, r.right - 1].every(x =>
            row.contains(document.elementFromPoint(x,y)));
      });
      if (all) return rects.map(r=>[r.left,r.top,r.width,r.height]);
    }
  }
  return null;
};
for (const marker of pending) {
  if (visible(marker)) throw Error("已有同名标记");
}
const check = () => {
  if (stopped || !pending.size || document.hidden) return;
  // Look up marker text only in the last few visible agent rows, keeping scroll work bounded.
  const rows = Array.from(panel.querySelectorAll('.timeline-row[data-role="agent"]'));
  const recent = rows.slice(-6).map(row => row.textContent);
  for (const marker of pending) {
    if (inflight.has(marker) || !recent.some(text => text.includes(marker))) continue;
    const added = Date.now();
    inflight.add(marker);
    requestAnimationFrame(() => {
      const rects = visible(marker);
      if (!rects) { inflight.delete(marker); return; }
      const first = Date.now();
      requestAnimationFrame(() => {
        inflight.delete(marker);
        const next = visible(marker);
        if (!next) return;
        pending.delete(marker);
        result.frames.push({marker,added,first,painted:Date.now(),rects,next,
          viewport:[innerWidth,innerHeight],focused:document.hasFocus()});
      });
    });
  }
};
const observer = new MutationObserver(check);
observer.observe(panel,{childList:true,subtree:true,characterData:true});
const changed = () => { if (document.hidden) result.hidden++; };
document.addEventListener("visibilitychange",changed);
document.addEventListener("scroll",check,true);
globalThis[key] = {result,disconnect(){
  result.interrupted = document.hidden || !panel.isConnected;
  result.unseen = [...pending];
  result.end = Date.now();
  stopped=true;
  observer.disconnect();
  document.removeEventListener("visibilitychange",changed);
  document.removeEventListener("scroll",check,true);
}};
return {start:result.start,markers:tokens};
