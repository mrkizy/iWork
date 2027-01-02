import { expect, it } from "vitest";
import { HistoryIndex } from "./history";
import type { Message } from "./model";

function persisted(message: Message) {
  return { seq: message.at, message };
}

function record(i: number): Message {
  return { id: "m" + i, text: String(i), role: "agent", files: [], at: i };
}

it("T-13 A-4：按页读满十万条记录，最早、最晚和跨页索引保持顺序", () => {
  const rows = new HistoryIndex();
  expect(rows.size).toBe(0);
  expect(rows.idAt(0)).toBeUndefined();
  for (let end = 100000; end > 0; end -= 100) {
    rows.prepend(Array.from({ length: 100 }, (_, i) => persisted(record(end - 99 + i))));
    expect(rows.ordinal("m100000")).toBe(-1);
    expect(rows.idAt(0)).toBe("m" + (end - 99));
  }
  expect(rows.size).toBe(100000);
  expect(rows.idAt(100000)).toBeUndefined();
  expect(rows.idAt(-1)).toBeUndefined();
  expect(rows.get("missing")).toBeUndefined();
  for (const n of [1, 99, 100, 101, 50000, 99999, 100000]) {
    const id = "m" + n;
    expect(rows.idAt(n - 1)).toBe(id);
    expect(rows.ordinal(id)).toBe(n - 100001);
    expect(rows.get(id)).toEqual(record(n));
  }
});

it("T-13：旧页重叠时保留已载入的新版，翻页不再读取先前的行", () => {
  const rows = new HistoryIndex();
  const newer = record(3);
  let read = 0;
  Object.defineProperty(newer, "id", {
    get() {
      read++;
      return "m3";
    },
  });
  rows.prepend([newer, record(4)].map(persisted));
  const count = read;
  rows.prepend([record(1), record(2), { ...record(3), text: "旧版" }].map(persisted));
  expect(read).toBe(count);
  expect(rows.size).toBe(4);
  expect(rows.get("m3")).toBe(newer);
  expect(rows.ordinal("m3")).toBe(-2);
  expect(rows.idAt(0)).toBe("m1");
});
