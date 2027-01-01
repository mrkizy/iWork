import { For, Match, Show, Switch, createSignal, onCleanup, onMount } from "solid-js";
import { Icon, type IconName } from "../ui/Icon";
import { Button, IconButton } from "../ui/Button";
import { createToaster } from "../ui/Toast";
import { type Transport } from "../bridge/call";
import { Context, createView, useView } from "./controller";
import { type Page, errorText } from "./model";
import { Notice } from "./Common";
import { Home } from "./Home";
import { Inbox } from "./Inbox";
import { Tree } from "./Tree";
import { Projects, Settings } from "./Projects";
import brand from "@design/icon/iwork-icon-white-256.png";

const pages: [Page, string, IconName][] = [
  ["home", "总入口", "home"],
  ["inbox", "收件箱", "inbox"],
  ["tree", "任务树", "branch"],
  ["projects", "项目", "folder"],
  ["settings", "设置", "settings"],
];

function Side() {
  const v = useView();
  return (
    <aside class="sidebar">
      <div class="brand">
        <img src={brand} alt="" />
        iWork
      </div>
      <nav aria-label="主导航">
        <For each={pages}>
          {([key, name, icon]) => (
            <button
              aria-current={v.page() === key ? "page" : undefined}
              onClick={() => {
                if (key === "home") v.focus();
                else if (key === "projects") v.projectPage();
                else if (key === "inbox") v.inbox("");
                else {
                  v.navigate(key);
                  if (key === "tree") v.selectProject("");
                }
              }}
            >
              <Icon name={icon} size={19} />
              <span>{name}</span>
              <span class="space" />
              <Show when={key === "inbox" && v.pending()}>
                <span class="count">{v.pending()}</span>
              </Show>
            </button>
          )}
        </For>
      </nav>
      <div class="side-divider" />
      <div class="row side-heading">
        项目
        <span class="space" />
        <IconButton
          icon="plus"
          label="添加项目"
          onClick={() => {
            v.projectPage();
            queueMicrotask(() => window.dispatchEvent(new Event("add-project")));
          }}
        />
      </div>
      <div class="scroll side-projects">
        <For
          each={v.projects()}
          fallback={
            <button class="no-projects" onClick={() => v.projectPage()}>
              还没有项目
            </button>
          }
        >
          {(project) => (
            <button
              classList={{ current: v.project() === project.id && v.page() === "tree" }}
              title={project.path}
              onClick={() => {
                if (project.missing) v.projectPage(project.id);
                else {
                  v.navigate("tree");
                  v.selectProject(project.id);
                  v.selectRoot("");
                }
              }}
            >
              <Icon name={project.missing ? "alert" : project.pinned ? "pin" : "folder"} />
              <span class="clipped">{project.name}</span>
            </button>
          )}
        </For>
      </div>
      <div class="space" />
      <footer class="side-footer">
        <div class="row">
          <i classList={{ offline: !v.ready() }} />
          {v.ready() ? "后台已连接" : "正在连接后台"}
        </div>
        <span>关窗后任务继续运行</span>
      </footer>
    </aside>
  );
}

function Body() {
  const v = useView();
  return (
    <main>
      <Show when={v.diagnostic()}>
        <div class="diagnostic">
          <Notice bad>{v.diagnostic()}　正在尝试重新连接</Notice>
        </div>
      </Show>
      <Switch>
        <Match when={v.page() === "home"}>
          <Home />
        </Match>
        <Match when={v.page() === "inbox"}>
          <Inbox />
        </Match>
        <Match when={v.page() === "tree"}>
          <Tree />
        </Match>
        <Match when={v.page() === "projects"}>
          <Projects />
        </Match>
        <Match when={v.page() === "settings"}>
          <Settings />
        </Match>
      </Switch>
    </main>
  );
}

export function App(props: { io: Transport }) {
  const toasts = createToaster();
  const v = createView(props.io, toasts.show);
  const [error, fail] = createSignal("");
  let detach: (() => void) | undefined;
  let closed = false;
  async function connect() {
    fail("");
    try {
      detach = await props.io.attach(
        v.patch,
        v.focus,
        (d) => {
          if (d.directory) {
            v.projectPage();
            v.drop(d);
          } else if (d.files || d.incoming) {
            const target = document.querySelector("textarea[data-accept-files]");
            if (
              document.querySelector('[aria-modal="true"]') ||
              (!target && document.querySelector("textarea"))
            ) {
              v.message("请在总入口、回复或插话输入框添加附件。");
              return;
            }
            if (!target) v.focus();
            v.drop(d);
          }
        },
        v.message,
      );
      if (closed) detach();
    } catch (e) {
      fail(errorText(e));
    }
  }
  onMount(() => void connect());
  onCleanup(() => {
    closed = true;
    detach?.();
  });
  return (
    <Context.Provider value={v}>
      <div class="desktop">
        <Side />
        <Show
          when={!error()}
          fallback={
            <section class="empty">
              <strong>连接桌面服务失败</strong>
              <p>{error()}</p>
              <Button onClick={connect}>重试</Button>
            </section>
          }
        >
          <Body />
        </Show>
      </div>
      <toasts.View />
    </Context.Provider>
  );
}
