import { readFileSync, readdirSync } from "node:fs";
import { expect, it } from "vitest";

it("T-13：任务界面沿用设计系统颜色，渐变中的颜色也要使用令牌", () => {
  const styles = new URL("../src/ade/", import.meta.url);
  const files = readdirSync(styles).filter((f) => f.endsWith(".css"));
  expect(files).toContain("tree.css");
  for (const file of files) {
    const css = readFileSync(new URL(file, styles), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
    expect(css, file).not.toMatch(/\b(?:rgba?|hsla?)\(|#[\da-f]{3,8}\b/i);
  }
});
