// 在 WebKit 隔离世界复用与 macOS 同一份测试脚本。
const step = JSON.parse(payload);
const response = {step: slot, time: Date.now() / 1000};
const page = (step) => {
  /* page.js */
};
const metrics = (step) => {
  /* measure.js */
};
try {
  if (step.op === "metrics" || step.op === "measure") {
    // WebKitGTK 在两次调用之间可能释放隔离世界，一次调用内完成整轮采样。
    response.metrics = metrics(step);
    if (step.op === "measure") {
      const trace = response.trace = {focus: document.hasFocus(), ticks: 0, samples: []};
      const deadline = performance.now()+75000;
      while (true) {
        await new Promise(resolve => setTimeout(resolve, 250));
        const expired = performance.now() >= deadline;
        const current = metrics({op:"metrics", stop:expired});
        ++trace.ticks;
        if (trace.ticks <= 4 || trace.ticks % 40 === 0 || current.complete || current.stopped) {
          trace.samples.push([trace.ticks, Date.now() - current.start, current.frames.length, document.hasFocus()]);
        }
        if (current.complete || current.stopped) {
          response.metrics = current;
          break;
        }
      }
    }
    response.visible = document.visibilityState === "visible";
  } else if (step.op !== "finish") {
    if (step.op !== "dump") {
      const before = performance.now();
      page(step);
      response.dispatch_ms = performance.now() - before;
      await new Promise(resolve => setTimeout(resolve, 90));
    }
    const before = performance.now();
    response.page = page({op:"dump"});
    response.observe_ms = performance.now() - before;
  }
} catch (e) {
  response.error = String(e);
}
return response;
