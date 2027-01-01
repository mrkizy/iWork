// 词法着色只产生原文切片和固定样式，绝不把代码交给 HTML 渲染器。
const languages = {
  c: ["c", "cpp", "c++", "csharp", "cs", "go", "java", "kotlin", "swift", "rust", "rs"],
  js: ["js", "jsx", "javascript", "ts", "tsx", "typescript"],
  python: ["python", "py"],
  shell: ["sh", "bash", "zsh", "shell"],
  json: ["json", "jsonc"],
};
type Mode = keyof typeof languages;
type Token = { kind: "comment" | "keyword" | "string" | "number"; text: string };
type Line = (string | Token)[];
const keywords = new Set(
  (
    "as async await break case catch class const continue default def do else enum export extends false finally fn " +
    "for from func function if impl import in interface let match mod new null package private public pub raise " +
    "return static struct switch this throw trait true try type use var void while yield mut self super " +
    "None True False with not and or is lambda pass elif except then fi done esac"
  ).split(" "),
);

function modeFor(language?: string | null) {
  const tag = language?.toLowerCase();
  if (tag) return (Object.keys(languages) as Mode[]).find((m) => languages[m].includes(tag));
}

function scan(line: string, mode: Mode, carry: string) {
  if (line.length > 8192) return { parts: [line], carry: "" };
  const hash = mode === "shell" || mode === "python";
  const token = /[A-Za-z_$][\w$]*|0[xX][\da-fA-F]+|\d+(?:\.\d+)?|\/[*/]|["'`#]/g;
  const parts: Line = [];
  let plain = 0;
  function mark(kind: Token["kind"], a: number, b: number) {
    if (plain < a) parts.push(line.slice(plain, a));
    parts.push({ kind, text: line.slice(a, b) });
    plain = b;
    token.lastIndex = b;
  }
  while (token.lastIndex < line.length) {
    const match = carry ? null : token.exec(line);
    if (!carry && !match) break;
    const word = match?.[0] ?? "";
    const start = match?.index ?? 0;
    if ((hash && word === "#") || (!hash && word === "//")) {
      mark("comment", start, line.length);
      break;
    }
    if (carry === "*/" || (!hash && word === "/*")) {
      const close = line.indexOf("*/", carry ? 0 : start + 2);
      mark("comment", start, close < 0 ? line.length : close + 2);
      carry = close < 0 ? "*/" : "";
    } else if (carry || word === "'" || word === '"' || (word === "`" && mode === "js")) {
      const delimiter =
        carry || (mode === "python" && line.startsWith(word.repeat(3), start) ? word.repeat(3) : word);
      let j = carry ? 0 : start + delimiter.length;
      carry = delimiter.length === 3 || delimiter === "`" ? delimiter : "";
      while (j < line.length) {
        if (line.startsWith(delimiter, j)) {
          j += delimiter.length;
          carry = "";
          break;
        }
        j += line[j] === "\\" && j + 1 < line.length ? 2 : 1;
      }
      mark("string", start, j);
    } else if (/^\d/.test(word)) {
      mark("number", start, token.lastIndex);
    } else if (keywords.has(word)) {
      mark("keyword", start, token.lastIndex);
    }
    if (parts.length > 512) return { parts: [line], carry: "" };
  }
  if (plain < line.length) parts.push(line.slice(plain));
  return { parts, carry };
}

// 完整行保留对象身份。尚未结束的一行下次可能成为新词元，必须连同上行的状态重算。
export function codeLines() {
  let prior = "";
  let mode: Mode | undefined;
  let saved: Line[] = [];
  let offset = 0;
  let carry = "";
  let cells = 0;
  return (value: string, language?: string | null): Line[] => {
    const next = modeFor(language);
    if (!next || mode !== next || !value.startsWith(prior) || value.length > 128 * 1024) {
      prior = "";
      mode = next;
      saved = [];
      offset = 0;
      carry = "";
      cells = 0;
      if (!next || value.length > 128 * 1024) return [[value]];
    }
    prior = value;
    // 限制高亮带来的节点总数。大量空行或短词元不能拖垮渲染。
    if (cells > 4096) return [[value]];
    while (offset < value.length) {
      const end = value.indexOf("\n", offset);
      if (end === -1) {
        const parts = scan(value.slice(offset), next, carry).parts;
        return cells + parts.length > 4096 ? [[value]] : [...saved, parts];
      }
      const line = scan(value.slice(offset, end + 1), next, carry);
      cells += line.parts.length;
      if (cells > 4096) {
        saved = [];
        return [[value]];
      }
      carry = line.carry;
      saved.push(line.parts);
      offset = end + 1;
    }
    return [...saved];
  };
}
