import { create } from "@bufbuild/protobuf";
import { screen } from "@solidjs/testing-library";
import { expect, it } from "vitest";
import { AdeViewPatchSchema } from "../gen/iwork/v1/ade_pb";
import { click, display, sample, encode } from "./test-kit";

it("O-7：总入口持续输出时进出任务详情，前后两段均保留且不串入任务输出", () => {
  const b = sample(1);
  b.reception.current = "query";
  b.ideas.query = {
    id: "query",
    original: { id: "q", text: "查状态", files: [], role: "user", at: 1 },
    task: "",
    reply: "",
    candidates: [],
    receipt: null,
    dispatched: false,
    done: false,
    error: "",
  };
  const { patch, focus } = display(b);
  const send = (task: string, messageId: string, text: string) =>
    patch(create(AdeViewPatchSchema, { deltas: [{ task, messageId, role: "agent", text }] }));
  send("query", "a", "分支甲");
  expect(screen.getByText("分支甲")).toBeInTheDocument();
  click("任务树");
  click("测试任务1");
  send("t1", "b", "另一个任务");
  send("query", "a", "仍在运行");
  focus();
  expect(screen.getByText("分支甲仍在运行")).toBeInTheDocument();
  expect(screen.queryByText("另一个任务")).not.toBeInTheDocument();
});

it("O-7：重连后再收到总入口的下一条消息时保留前文，持久记录替换流式表格", () => {
  const b = sample();
  b.reception.current = "query";
  b.ideas.query = {
    id: "query",
    original: { id: "q", text: "查状态", files: [], role: "user", at: 1 },
    task: "",
    reply: "先看任务。",
    candidates: [],
    receipt: null,
    dispatched: false,
    done: false,
    error: "",
  };
  const { patch } = display(b);
  const task = "query";
  const table = "\n\n|名称|状态|\n|---|---|\n|北港|排队中|";
  const send = (role: string, messageId: string, text: string) =>
    patch(create(AdeViewPatchSchema, { deltas: [{ task, messageId, role, text }] }));
  send("tool", "t", "查索引");
  send("agent", "a", table);
  send("subagent", "s", "内部说明");
  const check = () => {
    expect(screen.getByText("先看任务。")).toBeInTheDocument();
    expect(screen.getByRole("table")).toHaveTextContent("北港排队中");
    expect(screen.queryByText("内部说明")).not.toBeInTheDocument();
  };
  check();
  b.ideas.query.reply += table;
  const record = {
    task,
    message: { id: "a", text: table.trim(), role: "agent", at: 2, files: [] },
  };
  patch(
    create(AdeViewPatchSchema, {
      changes: [
        { collection: "ideas", id: task, valueJson: encode(b.ideas.query) },
        { collection: "records", id: "a", valueJson: encode(record) },
      ],
    }),
  );
  check();
  send("agent", "z", "\n\n刷新完毕。");
  check();
  expect(screen.getByText("刷新完毕。")).toBeInTheDocument();
  b.ideas.query.reply += "\n\n刷新完毕。";
  b.ideas.query.done = true;
  patch(create(AdeViewPatchSchema, { snapshotJson: encode(b) }));
  check();
  expect(screen.getByText("刷新完毕。")).toBeInTheDocument();
});
