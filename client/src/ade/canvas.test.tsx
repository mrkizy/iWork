import { fireEvent, screen, waitFor } from "@solidjs/testing-library";
import { it, expect } from "vitest";
import { sample, task, display, click } from "./test-kit";

it("T-1：缩放 500 个节点，滚动条覆盖全图，连线和卡片只绘制视口附近", async () => {
  const b = sample(1);
  for (let n = 2; n <= 500; n++) b.tasks["t" + n] = task(n, { parent: "t1", root: "t1", depth: 2 });
  display(b);
  click("任务树");
  const viewport = screen.getByRole("region", { name: "任务树画布" });
  Object.defineProperties(viewport, { clientWidth: { value: 780 }, clientHeight: { value: 680 } });
  await screen.findByRole("button", { name: "测试任务1" });
  const full = viewport.querySelector<HTMLElement>(".extent")!;
  const svg = viewport.querySelector<SVGSVGElement>(".links")!;
  const path = svg.querySelector("path")!;
  expect(parseFloat(full.style.height)).toBeGreaterThan(83000);
  expect(parseFloat(svg.getAttribute("height")!)).toBeLessThan(2800);
  expect(path.getAttribute("d")!.length).toBeLessThan(3000);
  expect(viewport.querySelectorAll(".tree-card").length).toBeLessThan(30);
  const middle = viewport.scrollTop + 340;
  for (let i = 0; i < 5; i++) click("缩小");
  expect(Math.abs(viewport.scrollTop + 340 - middle / 2)).toBeLessThan(1);
  expect(screen.getByRole("button", { name: "测试任务1" })).toBeInTheDocument();
  expect(path.getAttribute("d")!.length).toBeLessThan(3600);
  viewport.scrollTop = parseFloat(full.style.height) - 680;
  fireEvent.scroll(viewport);
  await screen.findByRole("button", { name: "测试任务500" });
  expect(screen.queryByRole("button", { name: "测试任务1" })).not.toBeInTheDocument();
  expect(path.getAttribute("d")!.length).toBeGreaterThan(40);
  click("定位根任务");
  await waitFor(() => expect(viewport.scrollTop).toBeLessThan(middle / 2));
  expect(screen.getByRole("button", { name: "测试任务1" })).toBeInTheDocument();
});

it("T-1 T-2 T-12：信件和用量变化时保持已聚焦节点的身份，移除子项时正常重排", async () => {
  const b = sample(1);
  b.tasks.t2 = task(2, { parent: "t1", root: "t1", depth: 2 });
  const { change } = display(b);
  click("任务树");
  const root = await screen.findByRole("button", { name: "测试任务1" });
  root.focus();
  const child = b.tasks.t2;
  change("tasks", "t2", { ...child, status: "completed", usage: { ...child.usage, total: 50 } });
  expect(root).toHaveFocus();
  expect(root).toHaveTextContent("1/1 子任务");
  expect(root).toHaveTextContent("合计 61 tokens");
  change("letters", "f", {
    id: "f",
    kind: "confirm",
    state: "pending",
    task: "t1",
    title: "选择",
    body: {},
    files: [],
  });
  expect(root).toHaveFocus();
  expect(root).toHaveTextContent("1 待答复");
  change("tasks", "t2");
  expect(root).toHaveFocus();
  expect(root).toHaveTextContent("0/0 子任务");
  expect(root).toHaveTextContent("合计 11 tokens");
  expect(screen.queryByRole("button", { name: "测试任务2" })).not.toBeInTheDocument();
});
