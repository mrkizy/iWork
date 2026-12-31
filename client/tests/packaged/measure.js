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
