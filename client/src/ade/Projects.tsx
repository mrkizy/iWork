import { For, Show, createEffect, createSignal, on, onCleanup, onMount, type JSX } from "solid-js";
import { Button, IconButton } from "../ui/Button";
import { ConfirmDialog } from "../ui/Dialog";
import { Icon } from "../ui/Icon";
import { Switch } from "../ui/Switch";
import { Empty, Field, ModelFields, Notice, ProviderSelect, Title } from "./Common";
import { catalogNotice, modelLabel } from "./ModelSelect";
import { useView } from "./controller";
import { defaultsVendor, errorText, type Project, type Settings as Config } from "./model";

const addModes = [
  ["add_project", "打开本机文件夹"],
  ["new_project", "新建项目"],
  ["clone_project", "从地址克隆"],
] as const;

function ProjectFiles(p: { project: Project }) {
  const v = useView();
  const [names, setNames] = createSignal<string[]>([]);
  const [problem, report] = createSignal("");
  createEffect(
    on([() => p.project.path, () => p.project.missing, v.ready, v.generation], () => {
      setNames([]);
      report("");
      if (p.project.missing || !v.ready()) return;
      let active = true;
      onCleanup(() => (active = false));
      void v.query<string[]>("project_files", { id: p.project.id }).then(
        (files) => {
          if (active) setNames(files);
        },
        (e) => {
          if (active) report(errorText(e));
        },
      );
    }),
  );
  return (
    <>
      <Show when={names().length}>
        <p class="sub">已识别 {names().join("、")}</p>
      </Show>
      <Show when={problem()}>
        <Notice bad>{problem()}</Notice>
      </Show>
    </>
  );
}

export function Projects() {
  const v = useView();
  const [adding, open] = createSignal(false);
  const [folder, startAt] = createSignal("");
  const [moving, move] = createSignal<Project>();
  const [remove, confirm] = createSignal<Project>();
  const [edit, settings] = createSignal<Project>();
  createEffect(() => {
    const f = v.dropped().directory;
    if (f) {
      startAt(f);
      open(true);
      v.drop({});
    }
  });
  function add() {
    startAt("");
    open(true);
  }
  onMount(() => window.addEventListener("add-project", add));
  onCleanup(() => window.removeEventListener("add-project", add));
  function close() {
    move();
    open(false);
  }
  async function removeProject() {
    if (await v.act("remove_project", { id: remove()!.id }, "已移除，项目文件和历史已保留")) confirm();
  }
  return (
    <div class="page">
      <Title title="项目" detail={v.projects().length + " 个项目"}>
        <Button variant="primary" onClick={add}>
          <Icon name="plus" />
          添加项目
        </Button>
      </Title>
      <div class="scroll">
        <div class="settings-body">
          <Show
            when={v.projects().length}
            fallback={
              <Empty title="先添加一个项目">
                <p>打开本机文件夹、新建项目，或从 Git 地址克隆。也可以将文件夹拖入窗口。</p>
                <Button variant="primary" onClick={add}>
                  选择添加方式
                </Button>
              </Empty>
            }
          >
            <For each={v.projects()}>
              {(p) => (
                <article class="project-card" classList={{ selected: p.id === v.project() }}>
                  <div class="row">
                    <Icon name="folder" size={20} />
                    <h2>{p.name}</h2>
                    <Show when={p.pinned}>
                      <span class="tag">
                        <Icon name="pin" size={12} />
                        置顶
                      </span>
                    </Show>
                    <span class="space" />
                    <IconButton
                      icon="pin"
                      label={p.pinned ? "取消置顶" : "置顶"}
                      onClick={() => v.act("pin_project", { id: p.id })}
                    />
                  </div>
                  <p class="path">{p.path}</p>
                  <ProjectFiles project={p} />
                  <Show when={p.missing}>
                    <Notice bad>找不到路径。请重新定位到带原项目标记的目录。</Notice>
                  </Show>
                  <div class="row wrap">
                    <span class="sub">
                      {Object.values(v.board.tasks).filter((t) => t.project === p.id).length} 个任务 ·{" "}
                      {v.providerName(p.vendor || v.board.settings.vendor)} ·{" "}
                      {p.checks.length ? p.checks.length + " 项检查" : "未配置检查"}
                    </span>
                    <span class="space" />
                    <Button variant="ghost" onClick={() => move(p)}>
                      重新定位
                    </Button>
                    <Button variant="ghost" onClick={() => confirm(p)}>
                      移除
                    </Button>
                    <Button onClick={() => settings(p)}>项目设置</Button>
                    <Button
                      onClick={() => {
                        v.navigate("tree");
                        v.selectRoot("");
                        v.selectProject(p.id);
                      }}
                    >
                      查看任务
                    </Button>
                  </div>
                </article>
              )}
            </For>
          </Show>
        </div>
      </div>
      <Show when={adding() || moving()}>
        <Add close={close} project={moving()} folder={folder()} />
      </Show>
      <Show when={edit()} keyed>
        {(p) => <ProjectSettings p={p} close={() => settings()} />}
      </Show>
      <Show when={remove()} keyed>
        {(p) => (
          <ConfirmDialog
            title={"移除「" + p.name + "」？"}
            confirmLabel="移除项目"
            onConfirm={removeProject}
            onCancel={() => confirm()}
          >
            只从项目列表移除。仓库文件和历史记录会保留，重新添加时可以恢复。
          </ConfirmDialog>
        )}
      </Show>
    </div>
  );
}

function Add(p: { close: () => void; project?: Project; folder: string }) {
  const v = useView();
  const [mode, select] = createSignal<string>(p.project ? "relocate_project" : "add_project");
  const [name, setName] = createSignal("");
  const [url, setUrl] = createSignal("");
  const [path, setPath] = createSignal(p.folder);
  const [init, offer] = createSignal(false);
  const [busy, working] = createSignal(false);
  const [error, fail] = createSignal("");
  const local = () => mode() === "add_project" || !!p.project;
  const close = () => {
    if (!busy()) p.close();
  };
  function location(value: string) {
    setPath(value);
    offer(false);
    fail("");
  }
  async function pick() {
    try {
      const folder = await v.io.call<string | null>("pick", "directory");
      if (folder) location(folder);
    } catch (e) {
      fail(errorText(e));
    }
  }
  async function submit() {
    if (busy()) return;
    working(true);
    fail("");
    v.setCloneStatus("");
    try {
      await v.cmd(init() ? "init_project" : mode(), {
        name: name().trim(),
        path: path().trim(),
        url: url().trim(),
        id: p.project?.id,
      });
      v.notify(p.project ? "已重新定位" : "已添加项目");
      p.close();
    } catch (e) {
      if (
        (e as { details?: { reason?: string } })?.details?.reason === "initialization_required" &&
        mode() === "add_project"
      )
        offer(true);
      fail(errorText(e));
    } finally {
      working(false);
    }
  }
  const label = () =>
    busy()
      ? v.cloneStatus() || "正在处理…"
      : init()
        ? "初始化并添加"
        : p.project
          ? "重新定位"
          : local()
            ? "添加"
            : mode() === "clone_project"
              ? "克隆"
              : "创建";
  return (
    <ConfirmDialog
      title={p.project ? "重新定位「" + p.project.name + "」" : "添加项目"}
      form
      error={error()}
      confirmLabel={label()}
      confirmDisabled={busy()}
      onCancel={close}
      onConfirm={submit}
    >
      <div class="stack">
        <Show when={!p.project}>
          <div class="segments">
            <For each={addModes}>
              {([key, text]) => (
                <button
                  type="button"
                  aria-pressed={mode() === key}
                  disabled={busy()}
                  onClick={() => {
                    select(key);
                    location("");
                  }}
                >
                  {text}
                </button>
              )}
            </For>
          </div>
        </Show>
        <Show when={mode() === "clone_project"}>
          <Field name="Git 地址" hint="由本机 Git 处理登录，请勿在地址里填写凭据。">
            <input
              class="iw-input"
              placeholder="https://… 或 git@…"
              value={url()}
              onInput={(e) => setUrl(e.currentTarget.value)}
              disabled={busy()}
            />
          </Field>
        </Show>
        <Show when={!local()}>
          <Field name={mode() === "new_project" ? "项目名" : "目录名（留空使用仓库名）"}>
            <input
              class="iw-input"
              value={name()}
              onInput={(e) => setName(e.currentTarget.value)}
              disabled={busy()}
            />
          </Field>
        </Show>
        <Field
          name={local() ? "项目目录" : "存放位置"}
          hint={local() ? "请选择仓库根目录。" : "默认放在 ~/iWork/projects 下。"}
        >
          <div class="row">
            <input
              class="iw-input"
              aria-label="目录路径"
              placeholder={local() ? "/…" : "~/iWork/projects"}
              value={path()}
              onInput={(e) => location(e.currentTarget.value)}
              disabled={busy()}
            />
            <Button onClick={pick} disabled={busy()}>
              浏览…
            </Button>
          </div>
        </Field>
        <Show when={init()}>
          <Notice>将运行 Git 初始化，并将此文件夹内未被忽略的文件加入首次提交。</Notice>
        </Show>
      </div>
    </ConfirmDialog>
  );
}

export function ProjectSettings(props: { p: Project; close: () => void }) {
  const v = useView();
  const [vendor, setVendor] = createSignal(props.p.vendor);
  const current = () => vendor() || v.board.settings.vendor;
  const [choice, setChoice] = createSignal({
    model_vendor: defaultsVendor(props.p, v.board.settings.vendor),
    model: props.p.model,
    effort: props.p.effort,
  });
  const retained = () => choice().model_vendor !== current() && !!(choice().model || choice().effort);
  const values = () => (retained() ? { model: "", effort: "" } : choice());
  const [checks, setChecks] = createSignal(props.p.checks.join("\n"));
  const [error, fail] = createSignal("");
  async function save() {
    try {
      await v.cmd("project_settings", {
        id: props.p.id,
        vendor: vendor(),
        ...choice(),
        checks: checks().split("\n"),
      });
      props.close();
    } catch (e) {
      fail(errorText(e));
    }
  }
  return (
    <ConfirmDialog
      title={props.p.name + " · 项目设置"}
      form
      confirmLabel="保存"
      onConfirm={save}
      onCancel={props.close}
      error={error()}
    >
      <div class="stack">
        <Field name="默认厂商">
          <ProviderSelect
            value={vendor()}
            empty="跟随全局设置"
            onChange={(s) => {
              setVendor(s);
              setChoice({ model_vendor: current(), model: "", effort: "" });
            }}
          />
        </Field>
        <Show when={retained()}>
          <Notice>
            已为 {v.providerName(choice().model_vendor)} 保留{" "}
            {[choice().model, choice().effort].filter(Boolean).join(" · ")}。 选择 {v.providerName(current())}{" "}
            的模型或思考强度将替换这组设置。
          </Notice>
        </Show>
        <ModelFields
          vendor={current()}
          model={values().model}
          setModel={(model) => setChoice({ ...values(), model_vendor: current(), model })}
          effort={values().effort}
          setEffort={(effort) => setChoice({ ...values(), model_vendor: current(), effort })}
        />
        <Field name="检查命令" hint="每行一条，在任务工作区中依次执行。遇错停止，总时限 30 分钟。">
          <textarea
            class="iw-input iw-input--area mono"
            placeholder="例如 pnpm test"
            value={checks()}
            onInput={(e) => setChecks(e.currentTarget.value)}
          />
        </Field>
      </div>
    </ConfirmDialog>
  );
}

function SettingRow(p: { title: string; hint?: string; children: JSX.Element }) {
  return (
    <div class="row setting-row">
      <div>
        <strong>{p.title}</strong>
        <Show when={p.hint}>
          <p class="sub">{p.hint}</p>
        </Show>
      </div>
      <span class="space" />
      {p.children}
    </div>
  );
}

export function Settings() {
  const v = useView();
  function projectHint(p: Project) {
    const name = [p.model, p.effort].filter(Boolean).join(" · ");
    if (!name) return "跟随厂商";
    const source = defaultsVendor(p, v.board.settings.vendor);
    return source === (p.vendor || v.board.settings.vendor)
      ? name
      : "仅 " + v.providerName(source) + " 使用 · " + name;
  }
  const [edit, open] = createSignal<Project>();
  const [draft, change] = createSignal<Config>({ ...v.board.settings });
  const [changed, mark] = createSignal(false);
  const [busy, saving] = createSignal(false);
  const [requested, setDetecting] = createSignal(false);
  const detecting = () =>
    requested() || Object.values(v.board.providers).some((p) => p.catalog_status === "loading");
  createEffect(
    on(
      () => v.board.settings.vendor,
      () => {
        if (!changed()) change({ ...v.board.settings });
      },
    ),
  );
  function update(patch: Partial<Config>) {
    change((c) => ({ ...c, ...patch }));
    mark(true);
  }
  async function save() {
    saving(true);
    if (await v.act("settings", draft(), "设置已保存")) mark(false);
    saving(false);
  }
  async function reset() {
    try {
      const r = await v.query<{ prompt: string }>("defaults");
      update({ prompt: r.prompt });
    } catch (e) {
      v.message(e);
    }
  }
  async function detect() {
    setDetecting(true);
    try {
      await v.act("detect", {}, "已开始重新检测");
    } finally {
      setDetecting(false);
    }
  }
  return (
    <div class="page">
      <Title title="设置">
        <Button disabled={!changed() || busy()} variant="primary" onClick={save}>
          {busy() ? "保存中…" : "保存设置"}
        </Button>
      </Title>
      <div class="scroll">
        <div class="settings-body">
          <h2>任务执行</h2>
          <section class="panel">
            <SettingRow title="并发上限" hint="1–16 个任务。等待答复时释放名额，总入口不占名额。">
              <input
                aria-label="并发上限"
                type="number"
                class="iw-input number"
                min="1"
                max="16"
                value={draft().parallel}
                onInput={(e) => update({ parallel: e.currentTarget.valueAsNumber })}
              />
            </SettingRow>
            <SettingRow title="默认厂商" hint="用于总入口和未指定厂商的根任务。">
              <ProviderSelect value={draft().vendor} onChange={(s) => update({ vendor: s })} />
            </SettingRow>
            <SettingRow title="全局快捷键" hint="唤起总入口并聚焦输入框。留空可停用。">
              <input
                aria-label="全局快捷键"
                class="iw-input shortcut"
                value={draft().shortcut}
                onInput={(e) => update({ shortcut: e.currentTarget.value })}
              />
            </SettingRow>
            <SettingRow title="登录自启" hint="登录系统时启动后台服务。">
              <Switch
                checked={draft().autostart}
                label="登录自启"
                onChange={(s) => update({ autostart: s })}
              />
            </SettingRow>
            <div class="stack small prompt">
              <div class="row">
                <strong>追加提示词</strong>
                <span class="space" />
                <span class="sub">{Array.from(draft().prompt).length} / 500</span>
                <Button variant="link" onClick={reset}>
                  恢复默认
                </Button>
              </div>
              <textarea
                class="iw-input iw-input--area"
                aria-label="追加提示词"
                rows="7"
                value={draft().prompt}
                onInput={(e) => update({ prompt: e.currentTarget.value })}
              />
            </div>
          </section>
          <div class="row section-title">
            <h2>厂商状态</h2>
            <span class="space" />
            <Button onClick={detect} disabled={detecting()}>
              <Icon name="refresh" />
              {detecting() ? "检测中…" : "重新检测"}
            </Button>
          </div>
          <section class="panel providers">
            <For each={Object.values(v.board.providers)} fallback={<p>正在检测本机命令行工具…</p>}>
              {(p) => (
                <div class="provider-status">
                  <div class="row">
                    <strong>{p.name}</strong>
                    <span class="sub">{p.version || "—"}</span>
                    <span class="space" />
                    <span class="tag" classList={{ ok: p.available, bad: !p.available }}>
                      {p.available ? "可用" : "不可用"}
                    </span>
                  </div>
                  <Show when={!p.available}>
                    <p class="bad-text">{p.reason}</p>
                  </Show>
                  <div class="sub">账户额度　{p.quota || "—"}</div>
                  <div class="sub">实际模型　{p.model || "—"}</div>
                  <details>
                    <summary>
                      模型列表 · {p.catalog_status === "loading" ? "正在获取…" : p.models.length || "—"}
                    </summary>
                    <p class="prose">{p.models.map((id) => modelLabel(p, id)).join("\n") || "—"}</p>
                  </details>
                  <Show when={catalogNotice(p)}>
                    <p class="sub">{catalogNotice(p)}</p>
                  </Show>
                </div>
              )}
            </For>
          </section>
          <Notice>任务以当前用户的完全权限运行。只在信任的仓库中工作，注意外部内容可能影响厂商行为。</Notice>
          <h2 class="section-title">项目设置</h2>
          <section class="panel">
            <For each={v.projects()} fallback={<span class="sub">添加项目后可设置默认模型和检查命令。</span>}>
              {(p) => (
                <SettingRow title={p.name} hint={projectHint(p)}>
                  <Button onClick={() => open(p)}>编辑</Button>
                </SettingRow>
              )}
            </For>
          </section>
        </div>
      </div>
      <Show when={edit()} keyed>
        {(p) => <ProjectSettings p={p} close={() => open()} />}
      </Show>
    </div>
  );
}
