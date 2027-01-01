import { describe, expect, it } from "vitest";
import { parseMarkdown } from "./Markdown";
import { codeLines } from "./codeLines";
import { markdownStream } from "./markdownStream";

function tree(value: unknown) {
  return JSON.parse(JSON.stringify(value, (key, item) => (key === "position" ? undefined : item)));
}

describe("T-13 流式 Markdown", () => {
  it("按已确认的顶层边界切分，长代码段内只处理增量", () => {
    const lengths: number[] = [];
    const read = markdownStream((v) => {
      lengths.push(v.length);
      return parseMarkdown(v);
    });
    const first = "一段 **很长** 的内容".repeat(100) + "\n\n";
    const a = read(first);
    const b = read(first + "下一段");
    expect(b[0]).toBe(a[0]);
    expect(lengths.at(-1)).toBe("下一段".length);
    let body = first + "下一段\n\n~~~rust\n";
    read(body);
    const count = lengths.length;
    for (let i = 0; i < 150; i++) read((body += "let n = " + i + ";\n"));
    expect(lengths).toHaveLength(count);
    body += "~~~\n\n结束。";
    expect(tree(read(body))).toEqual(tree(parseMarkdown(body).children));
    expect(lengths.at(-1)).toBeLessThan(body.length - first.length);
  });

  it("逐字、跨行、后补引用、重写和混合语法的结果与一次解析一致", () => {
    const samples = [
      "+ \n\n  \n\n      foo+ b\r\n2. ",
      "</pre>\n\n\n```ts\n**a**\n\n\n\n\n````\r<a>\n\n<https://a.test>\n\n",
      "# 标题\n\n**结论**。\n\n[外链][n]\n\n其它\n\n[n]: https://example.com/abc\n",
      "- 开始\n\n  列表续行\n\n   - 嵌套\n\n- 结束\n\n后文\n",
      "> | 字段 | 值 |\n> |---|---|\n> | A | 4 |\n\n---\n\n~~结束~~\n",
      "正文\n\n~~~js\nlet k=`x`;\n\n// a\n~~~\n\n  接上\n",
      "````rust\nfn main() {\n  ```\n}\n````\n\n* 完成\n",
      "  ~~~python\n  print(1)\n\n  ~~~\n\n    缩进\n\n    第二个\n下一段\n",
      "x\n\n<div>\n<b>x</b>\n\n</div>\n\n后文\n<!--\n\n-->\n",
      "前置\n\n段落\n===\n\n第二段\n\n[^1]\n\n补充\n\n[^1]: 说明\n",
      "一行\r\n\r\n二行\r\n\r\n~~~ts\r\n/* 跨行\r\n\r\n*/\r\n~~~\r\n",
      "~~~js\n\n\tconst a = 0;\n\r\n\u0000\n~~~\n\n🇨🇳 e\u0301\n\n🚦\n",
      "第一段\n\n下一段\n\n\uFEFF 不在开头的字节序标记\n---\n",
      "正文\n\n[标签]\n\n> 引用\n\n> [标签]: /path\n\n末尾",
    ];
    const read = markdownStream(parseMarkdown);
    for (const sample of samples) {
      for (const size of [1, 5, 17]) {
        for (let n = size; n < sample.length + size; n += size) {
          const part = sample.slice(0, n);
          expect(tree(read(part)), JSON.stringify(part)).toEqual(tree(parseMarkdown(part).children));
        }
      }
    }
    expect(read("")).toEqual([]);
  }, 20000);
});

it("I-9 词元拼接还原原文，分段与整段着色等价，完整行复用且长行安全降级", () => {
  const read = codeLines();
  const first = read("const a = 4;\n/* left", "ts");
  const second = read("const a = 4;\n/* left\nright */", "ts");
  expect(second[0]).toBe(first[0]);
  for (const [lang, value] of [
    ["py", 'a = """begin\n\nmiddle\nend"""\nprint("x") # a\n'],
    ["Rust", "pub fn x() { /* Note\n * */ let x = 4; }\n"],
    ["json", '{"enabled":true,"num":-1.42,"text":"a\\\\"}\n'],
    ["sh", "echo 'safe#' # one\n# two\n"],
    ["js", "const x=`a\nb`;\r\n/* *\n/ */ return 'x';\n// <img src=x>"],
    ["html", "<script>test()\n</script>"],
  ]) {
    for (let n = 1; n <= value.length; n++) {
      const text = value.slice(0, n);
      const lines = read(text, lang);
      expect(
        lines
          .flat()
          .map((t) => (typeof t === "string" ? t : t.text))
          .join(""),
      ).toBe(text);
      expect(lines).toEqual(codeLines()(text, lang));
    }
  }
  const lines = "\n".repeat(5000);
  expect(read(lines, "ts")).toEqual([[lines]]);
  expect(read(lines + "more", "ts")).toEqual([[lines + "more"]]);
  const huge = "0 ".repeat(70000);
  expect(read(huge, "js")).toEqual([[huge]]);
  expect(read("return 1;", "js").flat()).toContainEqual({ kind: "keyword", text: "return" });
});

it("T-13 I-9 已闭合程序之后追加说明时复用整个代码块", () => {
  const lengths: number[] = [];
  const parse = markdownStream((s) => {
    lengths.push(s.length);
    return parseMarkdown(s);
  });
  for (const sample of [
    "~~~rust\nfn a() {}\n~~~\n\n",
    "~~~rust\nfn b() {}\n~~~\n",
    "  ~~~~ts\n~~~\n  ~~~~~ \n\n",
    "```js\n" + "const value = 2;\n".repeat(4096) + "```\n\n",
    "导言\n\n~~~sh\necho done\n~~~\n\n第一句\n",
  ]) {
    const start = parse(sample);
    const n = start.find((v) => v.type === "code")!;
    expect(n).toBeTruthy();
    const before = lengths.length;
    let more = "";
    for (let k = 0; k < 15; k++) {
      more += "line " + k + "\n";
      const input = sample + more;
      const out = parse(input);
      expect(tree(out)).toEqual(tree(parseMarkdown(input).children));
      expect(out.find((v) => v.type === "code") === n).toBe(true);
    }
    expect(Math.max(...lengths.slice(before))).toBeLessThanOrEqual(more.length + 5);
  }
}, 20000);
