// 限定扫描产品源文件。旧库投影、金样本及其解码协议有意保留。
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const repo = fileURLToPath(new URL("../../", import.meta.url));
const read = (path: string) => readFileSync(join(repo, path), "utf8");

function productFiles(dir: string): string[] {
  return readdirSync(join(repo, dir), { withFileTypes: true }).flatMap((e) => {
    const path = join(dir, e.name);
    if (e.isDirectory()) return ["tests", "gen"].includes(e.name) ? [] : productFiles(path);
    return /\.(tsx?|css|rs)$/.test(e.name) && !/\b(test|tests)\./.test(e.name) ? [path] : [];
  });
}

describe("工程 2 · ADE 发布范围", () => {
  const forbidden =
    /审批档位|审批规则|沙箱|助手|轻松元素|自动审查|\b(?:assistant|approval_engine|ApprovalMode|AssistantConfig|iwork_memory|bypassSandbox|iw-playful-off)\b|CLAUDE_CODE_DISABLE_(?:AUTO_MEMORY|BACKGROUND_TASKS)|--disabled-tools/i;

  it("旧桥接、头像、表情和动效资源已经移除", () => {
    const retired = [
      "crates/iwork-bridge-claude",
      "crates/iwork-claude-hook",
      "crates/iwork-approval",
      "docs/design/design-system/characters",
      "docs/design/design-system/motion.css",
    ];
    expect(retired.filter((p) => existsSync(join(repo, p)))).toEqual([]);
    expect(read("client/src/ui/theme.css")).not.toContain("@design/motion.css");
  });
  it("可执行模块没有旧权限策略、助手、记忆或自动审查实现", () => {
    const dirs = [
      "client/src",
      "client/src-tauri/src",
      ...["iwork-app", "iwork-agent-acp", "iwork-core", "iwork-domain", "iwork-ports", "iwork-daemon"].map(
        (c) => "crates/" + c + "/src",
      ),
    ];
    expect(dirs.flatMap(productFiles).filter((f) => forbidden.test(read(f)))).toEqual([]);
  });
  it("检查能识别已废弃的控制开关", () => {
    for (const retired of [
      "ApprovalMode",
      "AssistantConfig",
      "CLAUDE_CODE_DISABLE_AUTO_MEMORY",
      "--disabled-tools",
      "iw-playful-off",
    ])
      expect(retired).toMatch(forbidden);
    const modules = productFiles("crates/iwork-agent-acp/src");
    expect(modules.some((file) => read(file).includes("agent-full-access"))).toBe(true);
    expect(productFiles("client/src").some((file) => file.endsWith("Tree.tsx"))).toBe(true);
  });
});
