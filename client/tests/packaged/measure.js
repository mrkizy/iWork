// 仅在托管测试的独立脚本环境运行。只操作已渲染的控件。隐藏时保留计时和可见性，不能算通过。
const key = "__iworkMeasure";
if (step.op === "metrics") {
  const active = globalThis[key];
  if (!active) throw Error("尚未开始计时");
  if (step.stop) active.stopped = true;
  return JSON.parse(JSON.stringify(active));
}
const count = Number(step.count || 300);
if (!Number.isInteger(count) || count < 1 || count > 3000) throw Error("样本数越界");
if (globalThis[key]) globalThis[key].stopped = true;
const test = step.test;
const results = globalThis[key] = {
  test, screen: [innerWidth,innerHeight], start: Date.now(), target:count,
  visibility: document.visibilityState, hidden: 0, changed: 0, frames: [], actions: [], shown: [],
  stopped: false, duration: 0, rendered: 0, complete: false,
};
const requireElement = css => {
  const elem = document.querySelector(css);
  if (!elem || !elem.getClientRects().length) throw Error("没有可见的 "+css);
  return elem;
};
// 预置十万条历史。先关闭详情再重新打开，连同请求、渲染及定位最新行的时间一起计入。
// 等最后一行位于可视区，再等下一次帧回调。记录全部帧间隔与每次切换用时。
if (test === "history") {
  let prior, started, rendered = false;
  const visibleLast = () => {
    const box = document.querySelector(".drawer .timeline");
    if (!box) return false;
    const {top, bottom} = box.getBoundingClientRect();
    return [...box.querySelectorAll(".timeline-row")].some(row => {
      if (!row.textContent.includes("第 99999 行历史数据")) return false;
      const r = row.getBoundingClientRect();
      return r.height > 0 && r.width > 0 && r.top < bottom && r.bottom > top;
    });
  };
  function openHistory(date) {
    if (results.stopped) return;
    try {
      if (document.visibilityState !== "visible") results.hidden++;
      if (prior !== undefined) results.frames.push(date-prior);
      prior = date;
      results.duration = Date.now() - results.start;
      if (started === undefined) {
        started = performance.now();
        requireElement('.tree-node[aria-label="核实报告第 0 节"]').click();
        const tab = [...requireElement(".drawer .tabs").querySelectorAll("button")]
          .find(el => el.textContent.trim() === "执行记录");
        if (!tab) throw Error("没有执行记录入口");
        tab.click();
        results.actions.push(performance.now()-started);
      } else if (rendered && visibleLast()) {
        results.shown.push(performance.now()-started);
        results.changed++;
        requireElement('.drawer [aria-label="关闭详情"]').click();
        if (results.changed === count) {
          results.complete = true;
          return;
        }
        started = undefined;
        rendered = false;
      } else {
        rendered = visibleLast();
        if (performance.now()-started > 10000) throw Error("最新一行未在十秒内显示");
      }
      requestAnimationFrame(openHistory);
    } catch(e) {
      results.error=String(e);
      results.stopped=true;
    }
  }
  requestAnimationFrame(openHistory);
  return {visibility:results.visibility,screen:results.screen,focus:document.hasFocus()};
}
const zoom = () => {
  const container = requireElement(".zoom");
  const up = requireElement('.zoom [aria-label="放大"]');
  const down = requireElement('.zoom [aria-label="缩小"]');
  const label = container.querySelector('[title="恢复原始大小"]');
  const scene = requireElement(".scene");
  let increasing = false;
  return () => {
    const before = scene.style.transform;
    const percent = parseInt(label.innerText);
    if (!Number.isFinite(percent)) throw Error("没有显示缩放百分比");
    if (percent <= 40) increasing = true;
    if (percent >= 130) increasing = false;
    (increasing ? up : down).click();
    results.rendered = scene.querySelectorAll(".tree-node").length;
    return before !== scene.style.transform;
  };
};
const scroll = css => {
  const box = requireElement(css);
  let dy = -110;
  results.extent = [box.scrollHeight,box.clientHeight];
  return () => {
    const old = box.scrollTop;
    if (old <= 1) dy=110;
    if (old >= box.scrollHeight-box.clientHeight-1) dy=-110;
    box.scrollTop += dy;
    return box.scrollTop !== old;
  };
};
const type = () => {
  const el = requireElement(".detail-compose textarea, .home textarea");
  el.focus();
  const original = el.value;
  if (original) throw Error("探针只操作空输入框");
  return index => {
    const c = index%2 ? "" : "测";
    el.value=c;
    el.dispatchEvent(new InputEvent("input",{bubbles:true,data:c,inputType:c?"insertText":"deleteContentBackward"}));
    return el.value===c;
  };
};
const actions = { zoom,scroll:()=>scroll(".timeline"),type,baseline:()=>()=>true };
if (!Object.hasOwn(actions,test)) throw Error("未知指标");
const act = actions[test]();
let previous, entered;
function measure(date) {
  if (results.stopped) return;
  try {
    if (document.visibilityState!=="visible") results.hidden++;
    if (previous!==undefined) {
      results.frames.push(date-previous);
      results.shown.push(performance.now()-entered);
    }
    results.duration=Date.now()-results.start;
    if (results.frames.length>=count) {
      results.complete=true;
      return;
    }
    entered=performance.now();
    if (act(results.frames.length)) results.changed++;
    results.actions.push(performance.now()-entered);
    previous=date;
    requestAnimationFrame(measure);
  } catch(e) {
    results.error=String(e);
    results.stopped=true;
  }
}
requestAnimationFrame(measure);
return {visibility:results.visibility,screen:results.screen,focus:document.hasFocus()};
