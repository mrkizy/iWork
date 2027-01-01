import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, existsSync, rmSync, symlinkSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { trimModules } from "./layout.mjs";

function fixture(t) {
  const temp = mkdtempSync(join(tmpdir(), "iwork-layout-"));
  t.after(() => rmSync(temp, { recursive: true, force: true }));
  const modules = join(temp, "node_modules");
  const add = (name) => {
    const file = join(modules, name);
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, name);
    return file;
  };
  return { modules, add };
}

test("V-2 保持两个发行包完整，只去掉依赖的开发文件", t => {
  const { modules, add } = fixture(t);
  const keep = [
    "@agentclientprotocol/claude-agent-acp/dist/api.d.ts",
    "@agentclientprotocol/claude-agent-acp/dist/main.js.map",
    "@agentclientprotocol/codex-acp/dist/index.js",
    "@agentclientprotocol/codex-acp/dist/index.js.map",
    "zod/LICENSE", "zod/v4/core/index.cjs", "zod/src/LICENSE.md",
    "lib/source.ts", "lib/loc/en.json", "lib/notice.txt", "lib/maps.json", "lib/test.mjs",
  ];
  const drop = [
    "zod/src/v4/index.ts", "lib/index.d.cts", "lib/index.d.mts", "lib/index.d.ts",
    "lib/main.js.map", "lib/tsconfig.tsbuildinfo",
    "@agentclientprotocol/sdk/dist/part.d.ts",
  ];
  [...keep, ...drop].forEach(add);
  trimModules(modules);
  trimModules(modules);
  for (const name of keep) assert.equal(readFileSync(join(modules, name), "utf8"), name);
  for (const name of drop) assert.ok(!existsSync(join(modules, name)), name);
});

test("V-2 依赖带链接时失败，不沿链接清理", t => {
  const { modules, add } = fixture(t);
  const data = add("../other/a.d.ts");
  mkdirSync(modules);
  symlinkSync(dirname(data), join(modules, "borrowed"), "dir");
  assert.throws(() => trimModules(modules), /链接/);
  assert.ok(existsSync(data));
});
