// 只描述窗口展示的投影。命令是否受理、何时启动、状态推进都由后台决定。
export type Id = string;
export type Status =
  | "queued"
  | "active"
  | "blocked"
  | "validating"
  | "review_ready"
  | "failed"
  | "cancelling"
  | "cancelled"
  | "completed";
export type Kind = "choice" | "confirm" | "topics" | "review" | "notice" | "resume" | "form";
export type Table<T> = Record<string, T>;
export type FileRef = { id: Id; name: string; mime: string; size: number; sha256: string };
export const roleNames: Record<string, string> = {
  user: "你",
  system: "iWork",
  agent: "执行记录",
  subagent: "子代理输出",
  plan: "计划",
  subagent_plan: "子代理计划",
  thought: "思考",
  tool: "工具",
  error: "运行错误",
};

export type Message = { id: Id; role: string; text: string; files: FileRef[]; at: number };
export type Provider = {
  id: Id;
  name: string;
  version: string;
  available: boolean;
  reason: string;
  models: string[];
  model_names?: Record<string, string>;
  catalog_status?: "ready" | "loading" | "empty" | "failed";
  model: string;
  efforts: string[];
  quota: string;
  images: boolean;
  image_support_known?: boolean;
};
export type Settings = { parallel: number; vendor: Id; prompt: string; shortcut: string; autostart: boolean };
export type Project = {
  id: Id;
  name: string;
  path: string;
  identity: string;
  pinned: boolean;
  removed: boolean;
  missing: boolean;
  last_active: number;
  vendor: Id;
  model_vendor?: Id;
  model: string;
  effort: string;
  checks: string[];
};
export function defaultsVendor(project: Project, global: string) {
  return project.vendor || project.model_vendor || global;
}
export type Task = {
  id: Id;
  project: Id;
  root: Id;
  parent: Id;
  depth: number;
  title: string;
  goal: string;
  original: string;
  background: string;
  reason: string;
  write_code: boolean;
  prerequisites: Id[];
  vendor: Id;
  model: string;
  effort: string;
  actual_model: string;
  workspace: {
    path: string;
    collection?: string;
    branch: string;
    base: string;
    target: string;
    dirty_source: boolean;
    merged: boolean;
  };
  status: Status;
  wait: "reply" | "children" | null;
  creator: string;
  created: number;
  started?: number;
  ended: number | null;
  priority: boolean;
  failures: number;
  check_failures: number;
  reminded: boolean;
  error: string;
  usage: { input: number; output: number; cached: number; total: number };
  delivery: Id;
  files: FileRef[];
  linked: Id;
  migrated: boolean;
  form: Id;
  merging: boolean;
  session: Id;
};
export type Delivery = {
  id: Id;
  task: Id;
  number: number;
  conclusion: string;
  revision: string;
  changes: string;
  checks: string;
  verify: string;
  remaining: string;
  outcome: string;
  created: number;
  files: FileRef[];
  diff: FileRef | null;
  check_log?: FileRef;
};
export type Placement = {
  title: string;
  project: Id;
  location: string;
  reason: string;
  goal: string;
  background: string;
  write_code: boolean;
  vendor: Id;
  parent: Id;
  existing: Id;
};
export type Idea = {
  id: Id;
  vendor?: Id;
  model?: string;
  actual_model?: string;
  images_by_path?: boolean;
  original: Message;
  reply: string;
  candidates: Placement[];
  receipt: Placement | null;
  task: Id;
  dispatched: boolean;
  done: boolean;
  error: string;
};
export type Option = { name: string; effect: string; cost: string };
export type Topic = { title: string; goal: string; background: string; write_code: boolean };
export type FormField = {
  type: string;
  title?: string;
  description?: string;
  enum?: string[];
  enumNames?: string[];
  default?: unknown;
  oneOf?: { title: string; const: string }[];
  anyOf?: { title: string; const: string }[];
  items?: FormField;
  minLength?: number;
  maxLength?: number;
  minimum?: number;
  maximum?: number;
};
export type LetterBody = Partial<Delivery> & {
  situation?: string;
  question?: string;
  impact?: string;
  recommendation?: string;
  rationale?: string;
  options?: Option[];
  description?: string;
  topics?: Topic[];
  text?: string;
  failure?: string;
  message?: string;
  requestedSchema?: { properties: Table<FormField>; required?: string[] };
};
export type Answer = {
  action: string;
  text: string;
  selected: number[];
  fields: Table<unknown> | null;
  files: FileRef[];
};
export type Letter = {
  id: Id;
  task: Id;
  kind: Kind;
  title: string;
  body: LetterBody;
  files: FileRef[];
  state: "pending" | "answered" | "withdrawn" | "unread" | "read";
  created: number;
  answer: Answer | null;
  answered_at: number | null;
  source: string;
};
export type Archive = { id: Id; title: string; at: number };
export type Board = {
  settings: Settings;
  providers: Table<Provider>;
  projects: Table<Project>;
  tasks: Table<Task>;
  letters: Table<Letter>;
  deliveries: Table<Delivery>;
  ideas: Table<Idea>;
  reception: { session: Id; vendor: Id; current: Id; queue: Id[] };
  archives: Table<Archive>;
};
export type History = { items: { seq: number; message: Message }[]; more: boolean };
export type Page = "home" | "inbox" | "tree" | "projects" | "settings";

export const statusText: Record<Status, string> = {
  queued: "排队中",
  active: "执行中",
  validating: "执行中",
  blocked: "等你答复",
  review_ready: "待验收",
  failed: "出错",
  completed: "已完成",
  cancelling: "已取消",
  cancelled: "已取消",
};
export const kinds: Record<Kind, string> = {
  choice: "选择",
  confirm: "确认",
  topics: "议题",
  review: "验收",
  notice: "通知",
  resume: "续接",
  form: "厂商提问",
};
export const ended = (t: Task) => ["completed", "cancelled", "failed"].includes(t.status);
export const vendorLocked = (t: Task) =>
  !["queued", "blocked"].includes(t.status) || !!t.session || t.started != null || t.failures > 0;
// 原生问卷保留活动回合，答复提交与厂商重新占用名额是两个时刻。
export function visibleStatus(t: Task, letters: Table<Letter>): Status {
  if (t.status !== "active" || !t.form) return t.status;
  const state = letters[t.form]?.state;
  return state === "answered" ? "queued" : state === "pending" ? "blocked" : t.status;
}
export const taskLabel = (t: Task, status: Status) =>
  t.merging ? "正在合入" : t.wait === "children" ? "等子任务" : statusText[status];
export const dates = new Intl.DateTimeFormat("zh-CN", {
  month: "numeric",
  day: "numeric",
  hour: "2-digit",
  minute: "2-digit",
  hour12: false,
});
export const time = (ms: number) => (ms ? dates.format(ms) : "");
export const units = Intl.NumberFormat("en-US");
export const formatSize = (n: number) =>
  n >= 1048576 ? `${(n / 1048576).toFixed(1)} MB` : n >= 1024 ? `${Math.ceil(n / 1024)} KB` : `${n} B`;
export function errorText(e: unknown) {
  if (typeof e === "object" && e !== null && "message" in e) return String(e.message);
  return String(e);
}
export const blank = (): Board => ({
  settings: { parallel: 4, vendor: "", prompt: "", shortcut: "", autostart: false },
  providers: {},
  projects: {},
  tasks: {},
  letters: {},
  deliveries: {},
  ideas: {},
  archives: {},
  reception: { current: "", queue: [], vendor: "", session: "" },
});
export const orderLetters = (a: Letter, b: Letter) =>
  Number(b.state === "pending") - Number(a.state === "pending") ||
  a.created - b.created ||
  a.id.localeCompare(b.id);
export const sortedProjects = (b: Board) =>
  Object.values(b.projects)
    .filter((p) => !p.removed)
    .sort(
      (a, b) =>
        Number(b.pinned) - Number(a.pinned) || b.last_active - a.last_active || a.name.localeCompare(b.name),
    );
export const shortcutLabel = (v: string) =>
  v
    .replace(
      /commandorcontrol|cmdorctrl/i,
      typeof navigator !== "undefined" && /Mac/.test(navigator.platform) ? "⌘" : "Ctrl",
    )
    .replace(/Shift/gi, "⇧")
    .replace(/Space/gi, "空格")
    .replace(/\+/g, " ");
