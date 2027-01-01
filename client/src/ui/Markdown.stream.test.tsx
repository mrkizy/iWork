import { render } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { expect, it, vi } from "vitest";
import { Markdown } from "./Markdown";

function live(initial: string) {
  const [body, update] = createSignal(initial);
  const view = render(() => <Markdown text={body()} onOpenLink={vi.fn()} />);
  return { root: view.container, update };
}

it("T-13 流入新段落时复用已经完成的标题和段落，替换时清除旧内容", () => {
  const prefix = "# 报告\n\n第一段 **完成**。\n\n";
  const { root, update } = live(prefix + "下一段\n");
  const title = root.querySelector("h1");
  const first = root.querySelector("strong");
  update(prefix + "下一段\n后续 *补充*。");
  expect(root.querySelector("h1")).toBe(title);
  expect(root.querySelector("strong")).toBe(first);
  expect(root.querySelector("em")).toHaveTextContent("补充");
  update("重试 **替换**");
  expect(root).not.toHaveTextContent("报告");
  expect(root.querySelector("strong")).toHaveTextContent("替换");
});

it("T-13 未结束代码的语法着色保留旧行和跨行注释，切换语言后失效", () => {
  const x = "```ts\nconst value = 1;\n/* 说明\n中";
  const { root, update } = live(x);
  const head = root.querySelector(".iw-code-keyword");
  expect(head).toHaveTextContent("const");
  expect(root.querySelector(".iw-code-number")).toHaveTextContent("1");
  update(x + '间 */ return "<img src=x>";\n```\n\n后文');
  expect(root.querySelector(".iw-code-keyword")).toBe(head);
  expect(root.querySelectorAll(".iw-code-comment")[1]).toHaveTextContent("中间 */");
  expect(root.querySelector(".iw-code-string")?.textContent).toBe('"<img src=x>"');
  expect(root.querySelector("img")).toBeNull();
  expect(root.querySelector("pre code")?.textContent).toBe(
    'const value = 1;\n/* 说明\n中间 */ return "<img src=x>";',
  );
  expect(root).toHaveTextContent("后文");
  update("~~~no-language\nconst value = 1;\n~~~");
  expect(root.querySelector(".iw-code-keyword")).toBeNull();
  expect(root.querySelector("code")?.textContent).toBe("const value = 1;");
});

it("I-9 代码内的标签和远程链接保留原文，行内代码不套用围栏着色", () => {
  const value = "def calc():\n    # <script>bad()</script>\n    return 'https://example.org/'";
  const { root } = live("前缀 `def`\n\n~~~python\n" + value + "\n~~~");
  expect(root.querySelector("pre code")?.textContent).toBe(value);
  expect(root.querySelectorAll(".iw-code-keyword")).toHaveLength(2);
  expect(root.querySelector("p code span, script, a, img, [role=link]")).toBeNull();
});
