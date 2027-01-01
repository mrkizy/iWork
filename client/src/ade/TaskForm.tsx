import { For, Show, createSignal } from "solid-js";
import { ConfirmDialog } from "../ui/Dialog";
import { Switch } from "../ui/Switch";
import { Field, ModelFields, Notice, ProjectSelect, ProviderSelect } from "./Common";
import { useView } from "./controller";
import { defaultsVendor, errorText, vendorLocked, type Task } from "./model";

export type TaskSeed = { parent?: Task; basedOn?: Task };

export function TaskForm(p: { seed: TaskSeed; close: () => void }) {
  const v = useView();
  const parent = p.seed.parent;
  const base = p.seed.basedOn;
  const [project, setProject] = createSignal(
    parent?.project || base?.project || v.project() || v.projects().find((q) => !q.missing)?.id || "",
  );
  const [title, setTitle] = createSignal(base?.title || "");
  const [goal, setGoal] = createSignal(base?.goal || "");
  const [background, context] = createSignal(base?.background || "");
  const [reason, why] = createSignal("");
  const [vendor, setVendor] = createSignal(base?.vendor || "");
  const [model, setModel] = createSignal(base?.model || "");
  const [effort, setEffort] = createSignal(base?.effort || "");
  const [code, write] = createSignal(base?.write_code ?? true);
  const [deps, depend] = createSignal<string[]>([]);
  const [error, fail] = createSignal("");
  const [busy, saving] = createSignal(false);
  const inherited = () => parent?.vendor || v.board.projects[project()]?.vendor || v.board.settings.vendor;
  const actual = () => vendor() || inherited();
  const defaults = () => {
    const current = v.board.projects[project()];
    return current && defaultsVendor(current, v.board.settings.vendor) === actual() ? current : undefined;
  };
  function choose(update: (s: string) => void) {
    return (value: string) => {
      if (value) setVendor(actual());
      update(value);
    };
  }
  const dependencies = () =>
    Object.values(v.board.tasks).filter((t) => t.root === parent?.root && t.id !== parent?.id);
  async function save() {
    saving(true);
    try {
      await v.cmd("create_task", {
        project: project(),
        title: title().trim(),
        goal: goal().trim(),
        write_code: code(),
        parent: parent?.id ?? "",
        background: background(),
        reason: reason(),
        vendor: vendor(),
        model: model(),
        effort: effort(),
        prerequisites: deps(),
      });
      p.close();
      v.notify(parent ? "已创建子任务" : "已创建任务");
      if (!parent) {
        v.selectProject("");
        v.selectRoot("");
        v.navigate("tree");
      }
    } catch (e) {
      fail(errorText(e));
    } finally {
      saving(false);
    }
  }
  return (
    <ConfirmDialog
      title={parent ? "新建子任务" : base ? "基于它新建任务" : "新建任务"}
      form
      onCancel={p.close}
      onConfirm={save}
      error={error()}
      confirmLabel="创建任务"
      confirmDisabled={busy() || !v.board.providers[actual()]?.available || !project()}
    >
      <div class="stack small">
        <Show when={parent}>
          <div class="sub">父任务　{parent?.title}</div>
        </Show>
        <div class="form-pair">
          <Field name="项目">
            <ProjectSelect
              value={project()}
              set={(s) => {
                setProject(s);
                setModel("");
                setEffort("");
              }}
            />
          </Field>
          <Field name="厂商">
            <ProviderSelect
              value={vendor()}
              onChange={(s) => {
                setVendor(s);
                setModel("");
                setEffort("");
              }}
              empty={"默认 · " + v.providerName(inherited())}
            />
          </Field>
        </div>
        <Show when={!v.board.providers[actual()]?.available}>
          <Notice bad>{v.board.providers[actual()]?.reason || "正在检测厂商"}，请选择可用的厂商。</Notice>
        </Show>
        <Field name="标题">
          <input
            class="iw-input"
            aria-label="任务标题"
            value={title()}
            onInput={(e) => setTitle(e.currentTarget.value)}
            placeholder="1–60 字"
          />
        </Field>
        <Field name="目标">
          <textarea
            class="iw-input"
            aria-label="任务目标"
            rows={3}
            value={goal()}
            onInput={(e) => setGoal(e.currentTarget.value)}
            placeholder="描述完成时应当看到的结果…"
          />
        </Field>
        <Show when={parent}>
          <Field name="派生原因">
            <input
              class="iw-input"
              value={reason()}
              onInput={(e) => why(e.currentTarget.value)}
              placeholder="为什么需要这个子任务？"
            />
          </Field>
        </Show>
        <Field name="补充背景（选填）">
          <textarea
            class="iw-input"
            rows={2}
            value={background()}
            onInput={(e) => context(e.currentTarget.value)}
            placeholder="只提供完成任务所需的背景…"
          />
        </Field>
        <div class="row">
          <Switch checked={code()} onChange={write} label="写代码" />
          <strong>写代码</strong>
          <span class="sub">{code() ? "创建独立工作区和分支" : "在独立任务目录中工作"}</span>
        </div>
        <Show when={parent && parent.project !== project()}>
          <Notice>跨项目子任务会单独发出验收信。</Notice>
        </Show>
        <details>
          <summary>模型、思考强度{parent ? "与前置任务" : ""}</summary>
          <div class="stack small">
            <ModelFields
              vendor={actual()}
              inherited={defaults()}
              model={model()}
              setModel={choose(setModel)}
              effort={effort()}
              setEffort={choose(setEffort)}
            />
            <Show when={parent && dependencies().length}>
              <Field name="前置任务（可多选）">
                <select
                  multiple
                  class="iw-select"
                  onChange={(e) => depend(Array.from(e.currentTarget.selectedOptions).map((o) => o.value))}
                >
                  <For each={dependencies()}>{(t) => <option value={t.id}>{t.title}</option>}</For>
                </select>
              </Field>
            </Show>
          </div>
        </details>
      </div>
    </ConfirmDialog>
  );
}

export function TaskModel(p: { task: Task; close: () => void }) {
  const v = useView();
  const [vendor, setVendor] = createSignal(p.task.vendor);
  const [model, setModel] = createSignal(p.task.model);
  const [effort, setEffort] = createSignal(p.task.effort);
  const [error, fail] = createSignal("");
  async function save() {
    try {
      await v.cmd("set_model", { id: p.task.id, vendor: vendor(), model: model(), effort: effort() });
      p.close();
      v.notify("下个回合使用新的设置");
    } catch (e) {
      fail(errorText(e));
    }
  }
  return (
    <ConfirmDialog
      title="任务模型"
      form
      confirmLabel="保存"
      error={error()}
      onCancel={p.close}
      onConfirm={save}
    >
      <div class="stack">
        <Field name="厂商" hint="任务开始后绑定厂商。模型与思考强度在下个回合生效。">
          <ProviderSelect
            value={vendor()}
            disabled={vendorLocked(p.task)}
            onChange={(s) => {
              setVendor(s);
              setModel("");
              setEffort("");
            }}
          />
        </Field>
        <ModelFields
          vendor={vendor()}
          model={model()}
          setModel={setModel}
          effort={effort()}
          setEffort={setEffort}
        />
      </div>
    </ConfirmDialog>
  );
}
