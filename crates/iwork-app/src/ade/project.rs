use super::*;
use iwork_domain::id::ProjectId;
use iwork_ports::project_files::{ProjectDirectories, ProjectMarkerStore};
use iwork_ports::vcs::{Detection, ProgressSink, VcsProvider};
use std::path::PathBuf;

fn err(e: impl ToString) -> Fault {
    Fault::invalid(e.to_string())
}

pub fn adding(op: &str) -> bool {
    matches!(
        op,
        "add_project" | "new_project" | "clone_project" | "init_project" | "relocate_project"
    )
}

/// 不能按客户端给出的文件名或路径扫描目录。
pub fn detected_files(
    board: &Board,
    id: &str,
    dirs: &impl ProjectDirectories,
) -> Result<Vec<&'static str>> {
    let p = board
        .projects
        .get(id)
        .filter(|p| !p.removed)
        .ok_or_else(|| Fault::missing("项目不存在"))?;
    let root = Path::new(&p.path);
    if p.missing || !root.is_absolute() {
        return Err(Fault::unavailable("请先重新定位项目目录"));
    }
    dirs.detected_files(root)
        .map_err(|e| Fault::unavailable(format!("无法识别项目文件，{e}")))
}

pub struct ProjectService<'a, V, D, M> {
    pub vcs: &'a V,
    pub dirs: &'a D,
    pub markers: &'a M,
    pub default_dir: &'a Path,
}

impl<V: VcsProvider, D: ProjectDirectories, M: ProjectMarkerStore> ProjectService<'_, V, D, M> {
    pub async fn prepare(
        &self,
        board: &Board,
        new_id: ProjectId,
        op: &str,
        arg: &Value,
        sink: impl ProgressSink + 'static,
    ) -> Result<Project> {
        let dest = optional(arg, "path").trim();
        if !dest.is_empty() && !Path::new(dest).is_absolute() {
            return Err(Fault::invalid("请提供绝对路径"));
        }
        let path = if matches!(op, "new_project" | "clone_project") {
            let parent = if dest.is_empty() {
                self.default_dir
            } else {
                Path::new(dest)
            };
            let name = optional(arg, "name").trim();
            let url = optional(arg, "url").trim().trim_end_matches('/');
            let name = if name.is_empty() && op == "clone_project" {
                url.rsplit(['/', ':'])
                    .next()
                    .unwrap_or_default()
                    .trim_end_matches(".git")
            } else {
                name
            };
            if op == "clone_project"
                && (url.is_empty()
                    || url.starts_with('-')
                    || url.contains("://")
                        && url.split("://").nth(1).is_some_and(|s| {
                            s.split('/')
                                .next()
                                .is_some_and(|a| a.contains('@') && !a.starts_with("git@"))
                        }))
            {
                return Err(Fault::invalid(
                    "使用不含凭据的克隆地址，由本机版本控制工具处理登录",
                ));
            }
            let target = self
                .dirs
                .create_project_dir(parent, name)
                .await
                .map_err(err)?;
            if op == "clone_project" {
                self.vcs
                    .clone_repository(url, &target, sink)
                    .await
                    .map_err(err)?;
            } else {
                self.vcs.init(&target).await.map_err(err)?;
            }
            target
        } else {
            let target = PathBuf::from(required(arg, "path")?);
            if op == "init_project"
                && matches!(
                    self.vcs.detect(&target).await.map_err(err)?,
                    Detection::NotVersionControlled
                )
            {
                self.vcs.init(&target).await.map_err(err)?;
            }
            target
        };
        let Detection::Repository { root, shared_dir } =
            self.vcs.detect(&path).await.map_err(err)?
        else {
            let mut f = Fault::invalid("该文件夹还没有版本控制，请先初始化并创建首次提交。");
            f.details = "initialization_required".into();
            return Err(f);
        };
        let identity = shared_dir.to_string_lossy().into_owned();
        let prior = board.projects.values().find(|p| p.identity == identity);
        let root = if let Some(prior) = prior.filter(|p| !p.missing) {
            PathBuf::from(&prior.path)
        } else {
            root.0
        };
        let marker = self.markers.read(&root).await.map_err(err)?;
        if op == "relocate_project" {
            let id = required(arg, "id")?;
            if !board.projects.contains_key(id) || marker.is_none_or(|m| m.to_string() != id) {
                return Err(Fault::conflict("所选目录的项目编号不匹配，无法重新定位"));
            }
        }
        let id = match marker {
            Some(id) => id,
            None => {
                let id = if let Some(p) = prior {
                    p.id.parse().map_err(err)?
                } else {
                    new_id
                };
                self.markers.write(&root, id).await.map_err(err)?;
                id
            }
        }
        .to_string();
        if prior.is_some_and(|p| p.id != id) {
            return Err(Fault::conflict("项目标记与已登记的仓库不一致"));
        }
        if board.projects.get(&id).is_some_and(|p| {
            !p.missing && !p.removed && p.identity != identity && op != "relocate_project"
        }) {
            return Err(Fault::conflict(
                "项目编号已经登记在其他目录，请先核对原路径",
            ));
        }
        let name = root
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        Ok(Project {
            id,
            name,
            path: root.to_string_lossy().into_owned(),
            identity,
            ..Default::default()
        })
    }
}
impl<W: Workspaces> Application<'_, '_, W> {
    pub fn register(&mut self, mut project: Project) -> Result<Value> {
        let id = project.id.clone();
        if let Some(old) = self.edit.board.projects.get(&id) {
            project.pinned = old.pinned;
            project.vendor.clone_from(&old.vendor);
            project.model_vendor.clone_from(&old.model_vendor);
            project.model.clone_from(&old.model);
            project.effort.clone_from(&old.effort);
            project.checks.clone_from(&old.checks);
        }
        project.last_active = self.edit.now;
        self.edit.board.projects.insert(id.clone(), project);
        Ok(json!({"id":id}))
    }
    pub(super) fn update_project(&mut self, id: &str, op: &str, arg: &Value) -> Result<()> {
        let vendor = optional(arg, "vendor");
        if op == "project_settings" && !vendor.is_empty() {
            ensure_provider(self.edit.board, vendor)?;
        }
        let global = &self.edit.board.settings.vendor;
        let p = self
            .edit
            .board
            .projects
            .get_mut(id)
            .filter(|p| !p.removed)
            .ok_or_else(|| Fault::missing("项目不存在"))?;
        match op {
            "remove_project" => p.removed = true,
            "pin_project" => p.pinned = !p.pinned,
            "project_settings" => {
                let cmds: Vec<String> = serde_json::from_value(arg["checks"].clone())?;
                save_defaults(p, global, arg)?;
                p.checks = cmds
                    .into_iter()
                    .filter(|cmd| !cmd.trim().is_empty())
                    .collect();
            }
            _ => return Err(Fault::invalid("未知项目操作")),
        }
        Ok(())
    }
}

fn save_defaults(p: &mut Project, global: &str, arg: &Value) -> Result<()> {
    let vendor = optional(arg, "vendor");
    let model = optional(arg, "model");
    let effort = optional(arg, "effort");
    let source = optional(arg, "model_vendor");
    let current = if vendor.is_empty() { global } else { vendor };
    let unchanged = p.vendor == vendor && p.model == model && p.effort == effort;
    if unchanged && (source.is_empty() || source == p.defaults_vendor(global)) {
        p.remember_defaults_vendor(global);
        return Ok(());
    }
    if !source.is_empty() && source != current && (!model.is_empty() || !effort.is_empty()) {
        return Err(Fault::conflict("默认厂商已更改，请重新选择模型和思考强度"));
    }
    p.vendor = vendor.into();
    p.model = model.into();
    p.effort = effort.into();
    p.model_vendor.clear();
    p.remember_defaults_vendor(global);
    Ok(())
}
