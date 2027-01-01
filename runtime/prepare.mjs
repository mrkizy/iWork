// 构建机做一次干净的锁文件安装，安装包内不运行包管理器。
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { trimModules } from "./layout.mjs";

const root = dirname(fileURLToPath(import.meta.url));
const pinned = readFileSync(join(root, ".node-version"), "utf8").trim();
if (process.versions.node !== pinned) {
  throw new Error("请使用 Node.js " + pinned + " 生成随包运行时");
}

const target = mkdtempSync(join(tmpdir(), "iwork-runtime-"));
try {
  for (const f of ["package.json", "package-lock.json"]) copyFileSync(join(root, f), join(target, f));
  execFileSync("npm", ["ci", "--omit=optional", "--omit=peer", "--ignore-scripts", "--no-audit", "--no-fund", "--no-bin-links"], {
    cwd: target, stdio: ["ignore", "ignore", "inherit"],
  });
  trimModules(join(target, "node_modules"));
  const node = join(target, "node");
  copyFileSync(process.execPath, node);
  copyFileSync(join(root, "NODE-LICENSE"), join(target, "NODE-LICENSE"));
  const spec = JSON.parse(readFileSync(join(target, "package.json"), "utf8"));
  for (const [name, expected] of Object.entries(spec.dependencies)) {
    const base = join(target, "node_modules", name);
    const installed = JSON.parse(readFileSync(join(base, "package.json"), "utf8"));
    const script = typeof installed.bin === "string" ? installed.bin : Object.values(installed.bin)[0];
    if (expected !== installed.version || !existsSync(join(base, script)) || !existsSync(join(base, "LICENSE"))) {
      throw new Error(name + " 版本、入口或许可证不符合要求");
    }
    const version = execFileSync(node, [join(base, script), "--version"], {
      cwd: target, timeout: 30000, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"],
    }).trim();
    if (version !== expected && version !== name + " " + expected) {
      throw new Error(name + " 启动后报告的版本与锁定版本不符");
    }
  }
  process.stdout.write(target);
} catch (error) {
  rmSync(target, { force: true, recursive: true });
  throw error;
}
