import { fireEvent, screen, waitFor } from "@solidjs/testing-library";
import { expect, it } from "vitest";
import { click, display, letter, sample } from "./test-kit";

function question() {
  return letter(1, "form", {
    message: "请决定票面图案",
    requestedSchema: {
      properties: {
        symbol: {
          type: "string",
          title: "图案",
          description: "用于正面",
          oneOf: [
            { const: "moon", title: "月牙" },
            { const: "shade", title: "阳伞" },
          ],
        },
        areas: {
          type: "array",
          title: "地区",
          items: {
            type: "string",
            enum: ["north", "south"],
            enumNames: ["北区", "南区"],
          },
        },
      },
      required: ["symbol"],
    },
  });
}

it("I-5 R-6：切页继续填写厂商表单，已提交的表单不带入其他信件", async () => {
  const b = sample(2);
  b.letters.l1 = question();
  b.letters.l2 = { ...question(), id: "l2", task: "t2", title: "第二份表单", created: 2 };
  const { call } = display(b);
  const field = () => screen.getByRole("combobox", { name: /图案/ });
  click(/收件箱/);
  fireEvent.change(field(), { target: { value: "moon" } });
  click("总入口");
  click(/收件箱/);
  expect(field()).toHaveValue("moon");
  click("提交答复");
  await waitFor(() => expect(field()).toHaveValue(""));
  expect(call).toHaveBeenCalledWith(
    "command",
    "reply",
    expect.objectContaining({
      id: "l1",
      answer: expect.objectContaining({ fields: { symbol: "moon" } }),
    }),
  );
});

it("I-3 I-5 R-6：后台中断后在同一封信原样答复，状态更新之前不能代填答案", async () => {
  const b = sample(1);
  b.letters.l1 = { ...question(), source: "runtime_interrupted" };
  b.tasks.t1.status = "blocked";
  b.tasks.t1.wait = "reply";
  const { call } = display(b);
  click(/收件箱/);
  expect(screen.getByText(/原回合已中断/)).toBeInTheDocument();
  const select = screen.getByRole("combobox", { name: /图案/ });
  expect(select).toHaveValue("");
  fireEvent.change(select, { target: { value: "shade" } });
  click("提交答复");
  await waitFor(() =>
    expect(call).toHaveBeenCalledWith(
      "command",
      "reply",
      expect.objectContaining({
        id: "l1",
        answer: expect.objectContaining({
          action: "accept",
          fields: { symbol: "shade" },
        }),
      }),
    ),
  );
});

it.each(["answered", "withdrawn"] as const)(
  "I-1 R-6：%s 的原表单保留问题、说明和所有选项，不再能答复",
  (state) => {
    const b = sample(1);
    b.letters.l1 = { ...question(), source: "runtime", state };
    if (state === "answered")
      b.letters.l1.answer = {
        action: "accept",
        text: "",
        fields: { symbol: "moon" },
        files: [],
        selected: [],
      };
    display(b);
    click(/收件箱/);
    click("全部");
    expect(screen.getByText("请决定票面图案")).toBeInTheDocument();
    expect(screen.getByText("用于正面")).toBeInTheDocument();
    expect(screen.getByText(/月牙、阳伞/)).toBeInTheDocument();
    expect(screen.getByText(/北区、南区/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "提交答复" })).not.toBeInTheDocument();
  },
);
