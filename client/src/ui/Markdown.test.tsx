import { render, screen, fireEvent } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { it, vi, expect } from "vitest";
import { Markdown } from "./Markdown";

it("T-13 纯文本、逐步出现的 Markdown 和代码块共用同一条执行记录", () => {
  const [body, setBody] = createSignal("核实数据行 123");
  const dom = render(() => <Markdown text={body()} onOpenLink={() => {}} />);
  expect(dom.container.querySelector("p")).toHaveTextContent("核实数据行 123");
  setBody("核实数据行 **123**");
  expect(dom.container.querySelector("strong")).toHaveTextContent("123");
  setBody("    缩进的代码");
  expect(dom.container.querySelector("pre code")).toHaveTextContent("缩进的代码");
  setBody("已经完成。");
  expect(dom.container.querySelector("p")).toHaveTextContent("已经完成。");
  expect(dom.container.querySelector("pre")).toBeNull();
});

it("I-9 厂商输入不能嵌入 HTML 或远程图片，链接只交给外部浏览器", () => {
  const onOpenLink = vi.fn();
  const dom = render(() => (
    <Markdown
      text={
        '<img src="x">\n\n[外链](https://example.com/) [错误链接](javascript:alert) ![截图](https://example.com/image.png)'
      }
      onOpenLink={onOpenLink}
    />
  ));
  expect(dom.container.querySelector("img,a,script")).toBeNull();
  expect(screen.queryByRole("link", { name: "错误链接" })).toBeNull();
  fireEvent.click(screen.getByRole("link", { name: "外链" }));
  expect(onOpenLink).toHaveBeenCalledWith("https://example.com/");
  expect(onOpenLink).toHaveBeenCalledTimes(1);
});
