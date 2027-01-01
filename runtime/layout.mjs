import { readdirSync, unlinkSync } from "node:fs";
import { join, relative, sep } from "node:path";

// 适配器保持 npm 发行内容。依赖的开发文件只在本次构建的暂存目录内去除。
export function trimModules(root) {
  for (const file of readdirSync(root, { withFileTypes: true, recursive: true })) {
    if (file.isDirectory()) continue;
    if (!file.isFile()) throw new Error("运行时只允许普通文件，不允许链接");
    const path = join(file.parentPath, file.name);
    const name = relative(root, path).split(sep).join("/");
    if (name.startsWith("@agentclientprotocol/claude-agent-acp/") ||
        name.startsWith("@agentclientprotocol/codex-acp/")) continue;
    if (/\.(?:map|d\.[cm]?ts|tsbuildinfo)$/.test(name) ||
        (name.startsWith("zod/src/") && name.endsWith(".ts"))) {
      unlinkSync(path);
    }
  }
}
