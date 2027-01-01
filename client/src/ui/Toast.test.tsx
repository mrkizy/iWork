import { render, screen } from "@solidjs/testing-library";
import { expect, it, vi } from "vitest";
import { createToaster } from "./Toast";
import { readFileSync } from "node:fs";
const style = readFileSync("src/ui/Toast.css", "utf8");

it("T-13 V-4 暂时提示避开底部输入区且不拦截操作，四秒后清除", () => {
  vi.useFakeTimers();
  const css = document.createElement("style");
  css.textContent = style;
  document.head.appendChild(css);
  try {
    const toasts = createToaster();
    render(() => <toasts.View />);
    const text = "下个回合使用新的设置";
    toasts.show(text);
    const stack = screen.getByRole("status");
    expect(stack).toHaveClass("iw-toasts");
    expect(style).toContain(".iw-toasts");
    const tip = screen.getByText(text);
    expect(stack.getAttribute("aria-live")).toBe("polite");
    expect(getComputedStyle(stack).pointerEvents).toBe("none");
    expect(getComputedStyle(tip).pointerEvents).toBe("none");
    expect(getComputedStyle(stack).top).toMatch(/^\d+px$/);
    expect(getComputedStyle(tip).overflowWrap).toBe("anywhere");
    vi.advanceTimersByTime(3999);
    expect(tip).toBeInTheDocument();
    vi.advanceTimersByTime(1);
    expect(tip).not.toBeInTheDocument();
  } finally {
    css.remove();
    vi.useRealTimers();
  }
});
