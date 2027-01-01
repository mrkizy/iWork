//! O-1–7、R-1、R-2、T-4：以绑定的来源驱动应用命令。
use iwork_app::ade::{Application, index, tools};
use iwork_core::ade::Edit;
use iwork_domain::ade::*;
use iwork_ports::ade::Workspaces;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

struct NoIo;
impl Workspaces for NoIo {
    fn capture(&self, _: &Path) -> Result<Workspace> {
        panic!()
    }
    fn prepare(&self, _: &Path, _: &Task, _: Option<&Task>) -> Result<Workspace> {
        panic!()
    }
    fn collect(&self, _: &Path, _: &Task, _: Option<&Task>) -> Result<Workspace> {
        panic!()
    }
    fn checkpoint(&self, _: &Task) -> Result<String> {
        panic!()
    }
    fn changes(&self, _: &Task) -> Result<(String, Vec<u8>)> {
        panic!()
    }
    fn integrate(&self, _: &Task, _: &Task, _: &str) -> Result<()> {
        panic!()
    }
    fn sync_target(&self, _: &Path, _: &Task) -> Result<String> {
        panic!()
    }
    fn incorporated(&self, _: &Path, _: &Task, _: &str) -> Result<bool> {
        panic!()
    }
    fn land(&self, _: &Path, _: &Task, _: &str, _: &str) -> Result<()> {
        panic!()
    }
    fn clean(&self, _: &Path, _: &Task, _: bool) -> Result<()> {
        panic!()
    }
}
fn new_id() -> Id {
    static N: AtomicUsize = AtomicUsize::new(1);
    N.fetch_add(1, Ordering::Relaxed).to_string()
}
fn board() -> Board {
    let mut b = Board::default();
    b.settings.vendor = "v".into();
    b.providers.insert(
        "v".into(),
        Provider {
            id: "v".into(),
            available: true,
            ..Default::default()
        },
    );
    for name in ["A", "B"] {
        b.projects.insert(
            name.into(),
            Project {
                id: name.into(),
                name: name.into(),
                ..Default::default()
            },
        );
    }
    b
}

#[test]
fn a1_fr19_inspects_registered_roots_only_and_reports_io_errors() {
    use iwork_app::ade::project::detected_files;
    use iwork_ports::project_files::{ProjectDirectories, ProjectFilesError};
    use std::path::PathBuf;

    struct Directories(PathBuf);
    impl ProjectDirectories for Directories {
        fn detected_files(
            &self,
            root: &Path,
        ) -> std::result::Result<Vec<&'static str>, ProjectFilesError> {
            if root == self.0.join("inaccessible") {
                return Err(ProjectFilesError::Io {
                    path: root.into(),
                    message: "访问被拒".into(),
                });
            }
            assert_eq!(root, self.0);
            Ok(vec!["REVIEW.md"])
        }
        async fn create_project_dir(
            &self,
            _: &Path,
            _: &str,
        ) -> std::result::Result<PathBuf, ProjectFilesError> {
            unreachable!("只读查询不应创建目录")
        }
    }
    let mut b = board();
    let dirs = Directories(std::env::temp_dir().join("test-project"));
    let inspect = |b: &Board, id: &str| detected_files(b, id, &dirs);
    assert_eq!(inspect(&b, "/tmp").unwrap_err().code, Code::NotFound);
    assert_eq!(inspect(&b, "A").unwrap_err().code, Code::Unavailable);
    b.projects.get_mut("A").unwrap().path = dirs.0.to_string_lossy().into_owned();
    assert_eq!(inspect(&b, "A").unwrap(), ["REVIEW.md"]);
    b.projects.get_mut("A").unwrap().path =
        dirs.0.join("inaccessible").to_string_lossy().into_owned();
    let err = inspect(&b, "A").unwrap_err();
    assert!(err.message.contains("访问被拒"));
    b.projects.get_mut("A").unwrap().missing = true;
    assert_eq!(inspect(&b, "A").unwrap_err().code, Code::Unavailable);
    b.projects.get_mut("A").unwrap().removed = true;
    assert_eq!(inspect(&b, "A").unwrap_err().code, Code::NotFound);
}
fn idea(a: &mut Application<NoIo>) -> Id {
    let q = a
        .user(
            "submit_idea",
            json!({"text":" 原话\n保持不动 "}),
            vec![FileRef {
                name: "f".into(),
                ..Default::default()
            }],
        )
        .unwrap();
    let id = q["message_id"].as_str().unwrap().to_owned();
    a.edit.board.reception.current = id.clone();
    id
}
fn candidate(p: &str) -> Value {
    json!({"title":"指明任务","goal":"目标","project":p,"reason":"明确指向","background":"背景","write_code":false})
}

#[test]
fn o1_o5_reception_does_not_block_or_invent_a_project() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 7, new_id);
    let mut a = Application {
        edit: &mut e,
        spaces: &NoIo,
    };
    let i = idea(&mut a);
    let j = idea(&mut a);
    assert_eq!(a.edit.board.reception.queue, [i, j]);
    a.edit.board.projects.clear();
    let k = idea(&mut a);
    assert!(a.edit.board.ideas[&k].reply.contains("添加项目"));
    assert!(a.edit.board.tasks.is_empty());
}
#[test]
fn o1_o4_o5_composer_choice_survives_the_queue_and_both_placement_paths() {
    for ask in [false, true] {
        let mut b = board();
        b.providers.insert(
            "other".into(),
            Provider {
                id: "other".into(),
                available: true,
                models: vec!["selected".into(), "new".into()],
                ..Default::default()
            },
        );
        for project in b.projects.values_mut() {
            project.vendor = "v".into();
            project.model = "unrelated".into();
            project.effort = "unrelated".into();
        }
        let mut e = Edit::new(&mut b, 10, new_id);
        let mut a = Application {
            edit: &mut e,
            spaces: &NoIo,
        };
        let original = " 甲\n乙 ";
        let response = a
            .user(
                "submit_idea",
                json!({
                    "text":original, "vendor":"other", "model":"selected"
                }),
                vec![FileRef {
                    name: "notes".into(),
                    ..Default::default()
                }],
            )
            .unwrap();
        let id = response["message_id"].as_str().unwrap();
        let later = idea(&mut a);
        assert_eq!(a.edit.board.settings.vendor, "v");
        assert_eq!(a.edit.board.reception.queue, [id, &later]);
        let saved = serde_json::to_value(&a.edit.board.ideas).unwrap();
        assert_eq!(saved[id]["vendor"], "other");
        assert_eq!(saved[id]["model"], "selected");
        assert_eq!(saved[&later]["vendor"], "v");
        assert!(saved[&later]["model"].is_null());
        a.edit.board.ideas = serde_json::from_value(saved).unwrap();
        a.edit.board.reception.current = id.into();
        let mut arg = candidate("A");
        arg["vendor"] = json!("v");
        let created = if ask {
            a.tool(
                ORCHESTRATOR,
                "iwork_ask_placement",
                json!({
                    "message_id":id,"candidates":[arg,candidate("B")]
                }),
                vec![],
            )
            .unwrap();
            assert!(
                a.edit.board.ideas[id]
                    .candidates
                    .iter()
                    .all(|p| p.vendor == "other")
            );
            a.user("select_placement", json!({"id":id,"index":0}), vec![])
                .unwrap()
        } else {
            arg["message_id"] = json!(id);
            a.tool(ORCHESTRATOR, "iwork_create_task", arg, vec![])
                .unwrap()
        };
        let task = created["task"].as_str().unwrap();
        let t = a.edit.task(task).unwrap();
        assert_eq!(
            (&*t.vendor, &*t.model, &*t.effort),
            ("other", "selected", "")
        );
        assert_eq!(t.original, original);
        assert_eq!(t.files[0].name, "notes");
        a.user("set_model", json!({"id":task,"model":"new"}), vec![])
            .unwrap();
        let moved = a
            .user("reassign", json!({"id":id,"project":"B"}), vec![])
            .unwrap();
        assert_eq!(
            a.edit.task(moved["task"].as_str().unwrap()).unwrap().model,
            "new"
        );
    }
}

#[test]
fn a3_r7_do_not_apply_a_project_model_or_effort_to_a_different_vendor() {
    let mut b = board();
    b.providers.insert(
        "other".into(),
        Provider {
            id: "other".into(),
            available: true,
            models: vec!["shared".into()],
            ..Default::default()
        },
    );
    b.providers.get_mut("v").unwrap().models = vec!["shared".into()];
    let mut e = Edit::new(&mut b, 7, new_id);
    let mut a = Application {
        edit: &mut e,
        spaces: &NoIo,
    };
    a.user(
        "project_settings",
        json!({"id":"A", "vendor":"", "model":"shared", "effort":"deep", "checks":[]}),
        vec![],
    )
    .unwrap();

    let mut observed = Vec::new();
    for (global, chosen) in [("v", "other"), ("other", ""), ("other", "v"), ("v", "")] {
        let mut settings = a.edit.board.settings.clone();
        settings.vendor = global.into();
        a.edit.settings(settings).unwrap();
        let mut draft = candidate("A");
        draft["vendor"] = json!(chosen);
        let response = a.user("create_task", draft, vec![]).unwrap();
        let t = a.edit.task(response["ids"][0].as_str().unwrap()).unwrap();
        observed.push((t.vendor.clone(), t.model.clone(), t.effort.clone()));
    }
    let values = |v: &str, m: &str, e: &str| (v.to_owned(), m.to_owned(), e.to_owned());
    assert_eq!(
        observed,
        [
            values("other", "", ""),
            values("other", "", ""),
            values("v", "shared", "deep"),
            values("v", "shared", "deep")
        ]
    );
}

#[test]
fn a3_old_defaults_survive_switch_relocation_and_check_edits_without_rebinding() {
    let mut b = board();
    b.providers.insert(
        "other".into(),
        Provider {
            available: true,
            ..Default::default()
        },
    );
    let p = b.projects.get_mut("A").unwrap();
    p.effort = "strong".into();
    let mut e = Edit::new(&mut b, 7, new_id);
    let mut a = Application {
        edit: &mut e,
        spaces: &NoIo,
    };
    let mut settings = a.edit.board.settings.clone();
    settings.vendor = "other".into();
    a.edit.settings(settings).unwrap();
    a.register(Project {
        id: "A".into(),
        path: "moved".into(),
        ..Default::default()
    })
    .unwrap();
    let mut changes = json!({"id":"A","model_vendor":"v","effort":"strong","checks":["test"]});
    a.user("project_settings", changes.clone(), vec![]).unwrap();
    let p = &a.edit.board.projects["A"];
    assert_eq!(p.checks, ["test"]);
    assert_eq!(serde_json::to_value(p).unwrap()["model_vendor"], "v");

    changes["model"] = json!("changed-before-global-switch");
    assert!(a.user("project_settings", changes.clone(), vec![]).is_err());
    changes["model_vendor"] = json!("other");
    changes["effort"] = json!("");
    a.user("project_settings", changes.clone(), vec![]).unwrap();
    let source =
        |b: &Board| serde_json::to_value(&b.projects["A"]).unwrap()["model_vendor"].clone();
    assert_eq!(source(a.edit.board), "other");
    changes["model"] = json!("");
    a.user("project_settings", changes, vec![]).unwrap();
    assert!(source(a.edit.board).is_null());
}

#[test]
fn v1_r7_composer_rejects_stale_choices_and_preserves_defaults() {
    let mut b = board();
    b.providers.get_mut("v").unwrap().models = vec!["m1".into()];
    b.providers.insert(
        "p".into(),
        Provider {
            id: "p".into(),
            available: true,
            models: vec!["m2".into()],
            ..Default::default()
        },
    );
    let p = b.projects.get_mut("A").unwrap();
    p.vendor = "p".into();
    p.model = "m2".into();
    let mut e = Edit::new(&mut b, 10, new_id);
    let mut a = Application {
        edit: &mut e,
        spaces: &NoIo,
    };
    for invalid in [
        json!({"text":"a","vendor":"missing"}),
        json!({"text":"b","vendor":"v","model":"m2"}),
    ] {
        assert!(a.user("submit_idea", invalid, vec![]).is_err());
    }
    assert!(a.edit.board.reception.queue.is_empty() && a.edit.board.ideas.is_empty());
    let defaults = idea(&mut a);
    let mut arg = candidate("A");
    arg["message_id"] = json!(defaults);
    let created = a
        .tool(ORCHESTRATOR, "iwork_create_task", arg, vec![])
        .unwrap();
    let task = created["task"].as_str().unwrap();
    let selected = a
        .user("submit_idea", json!({"text":"追加","model":"m1"}), vec![])
        .unwrap();
    let id = selected["message_id"].as_str().unwrap();
    a.edit.board.reception.current = id.into();
    a.tool(
        ORCHESTRATOR,
        "iwork_append_to_task",
        json!({
            "task":task,"message_id":id,"reason":"原任务补充"
        }),
        vec![],
    )
    .unwrap();
    let t = a.edit.task(task).unwrap();
    assert_eq!((&*t.vendor, &*t.model), ("p", "m2"));
}

#[test]
fn o2_o3_o6_o7_receipt_restores_original_limits_index_and_relinks() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 7, new_id);
    let mut a = Application {
        edit: &mut e,
        spaces: &NoIo,
    };
    let id = idea(&mut a);
    let mut args = candidate("A");
    args["message_id"] = json!("forged");
    assert!(
        a.tool(ORCHESTRATOR, "iwork_create_task", args.clone(), vec![])
            .is_err()
    );
    args["message_id"] = json!(id);
    args["goal"] = json!("中".repeat(220));
    let output = a
        .tool(ORCHESTRATOR, "iwork_create_task", args.clone(), vec![])
        .unwrap();
    assert!(
        a.tool(ORCHESTRATOR, "iwork_create_task", args, vec![])
            .is_err()
    );
    let task = output["task"].as_str().unwrap();
    let t = a.edit.task(task).unwrap();
    assert_eq!(t.original, " 原话\n保持不动 ");
    assert_eq!(t.background, "背景");
    assert_eq!(t.files[0].name, "f");
    assert_eq!(output["receipt"]["vendor"], "v");
    let list = index(a.edit.board, &json!({"status":"queued","project":"A"}));
    assert_eq!(list[0].as_object().unwrap().len(), 6);
    assert_eq!(list[0]["goal"].as_str().unwrap().chars().count(), 200);
    assert!(index(a.edit.board, &json!({"keyword":"原话"})).is_empty());
    assert!(
        a.tool(
            ORCHESTRATOR,
            "iwork_cancel_task",
            json!({"message_id":"wrong","task":task}),
            vec![]
        )
        .is_err()
    );
    let new = a
        .user("reassign", json!({"id":id,"project":"B"}), vec![])
        .unwrap();
    let t2 = a.edit.task(new["task"].as_str().unwrap()).unwrap();
    assert_eq!(t2.original, " 原话\n保持不动 ");
    assert_eq!(t2.project, "B");
    assert_eq!(t2.linked, task);
    assert_eq!(a.edit.task(task).unwrap().linked, t2.id);
    assert_eq!(a.edit.task(task).unwrap().status, Status::Cancelling);
}
#[test]
fn o4_choices_are_deferred_and_single_use() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 7, new_id);
    let mut a = Application {
        edit: &mut e,
        spaces: &NoIo,
    };
    let id = idea(&mut a);
    assert!(
        a.tool(
            ORCHESTRATOR,
            "iwork_ask_placement",
            json!({"message_id":id,"candidates":[candidate("A")]}),
            vec![]
        )
        .is_err()
    );
    a.tool(
        ORCHESTRATOR,
        "iwork_ask_placement",
        json!({"message_id":id,"candidates":[candidate("A"),candidate("B")]}),
        vec![],
    )
    .unwrap();
    assert!(a.edit.board.tasks.is_empty());
    let pick = json!({"id":id,"index":1});
    a.user("select_placement", pick.clone(), vec![]).unwrap();
    assert!(a.user("select_placement", pick, vec![]).is_err());
    assert_eq!(a.edit.board.tasks.values().next().unwrap().project, "B");
}
#[test]
fn r1_r2_bound_catalog_and_no_forged_caller() {
    assert_eq!(tools::catalog(true).len(), 7);
    assert_eq!(tools::catalog(false).len(), 5);
    assert!(DEFAULT_PROMPT.chars().count() <= 500 && tools::DISPATCH_PROMPT.chars().count() <= 500);
    assert!(tools::DISPATCH_PROMPT.contains("发信、派生子任务和提交成果由任务执行"));
    assert!(tools::DISPATCH_PROMPT.contains("分派后只报告分派结果"));
    for t in tools::catalog(false) {
        let name = t["name"].as_str().unwrap();
        assert!(!tools::allowed(true, name));
        assert!(!tools::DISPATCH_PROMPT.contains(name));
    }
    for t in tools::catalog(true) {
        assert!(!tools::allowed(false, t["name"].as_str().unwrap()));
    }
    let mut b = board();
    let mut e = Edit::new(&mut b, 7, new_id);
    let mut a = Application {
        edit: &mut e,
        spaces: &NoIo,
    };
    let created = a.user("create_task", candidate("A"), vec![]).unwrap();
    let id = created["ids"][0].as_str().unwrap();
    a.edit.start(id).unwrap();
    assert!(
        a.tool(
            id,
            "iwork_send_letter",
            json!({"task":"forged","kind":"notice","title":"a","text":"b"}),
            vec![]
        )
        .is_err()
    );
    assert!(a.tool(id, "iwork_reply", json!({}), vec![]).is_err());
    assert!(
        a.tool(ORCHESTRATOR, "iwork_submit_result", json!({}), vec![])
            .is_err()
    );
    assert!(a.edit.board.letters.is_empty());
}

#[test]
fn t6_t7_r3_dispatch_and_child_progress_tell_parent_how_to_release_slot() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 7, new_id);
    let mut a = Application {
        edit: &mut e,
        spaces: &NoIo,
    };
    let created = a.user("create_task", candidate("A"), vec![]).unwrap();
    let id = created["ids"][0].as_str().unwrap();
    a.edit.start(id).unwrap();
    let receipt = a
        .tool(
            id,
            "iwork_spawn_tasks",
            json!({"tasks":[candidate("A")]}),
            vec![],
        )
        .unwrap();
    let child = receipt["tasks"][0].as_str().unwrap();
    let progress = a.tool(id, "iwork_get_task", json!({}), vec![]).unwrap();
    let specific = a
        .tool(id, "iwork_get_task", json!({"child":child}), vec![])
        .unwrap();
    for result in [receipt, progress, specific] {
        let next = result["next_step"].as_str().unwrap();
        assert!(next.contains("结束本轮") && next.contains("自动") && next.contains("轮询"));
    }
}
#[test]
fn t6_t7_topic_reply_does_not_ask_parent_to_poll() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 7, new_id);
    let mut a = Application {
        edit: &mut e,
        spaces: &NoIo,
    };
    let created = a.user("create_task", candidate("A"), vec![]).unwrap();
    let id = created["ids"][0].as_str().unwrap();
    a.edit.start(id).unwrap();
    let topic = json!({"title":"测试","goal":"检查","background":"进度","write_code":false});
    let letter = a
        .edit
        .send(
            id,
            json!({"kind":"topics","title":"拆分","description":"两个模块","topics":[topic,topic]}),
            vec![],
        )
        .unwrap();
    a.edit.end_turn(id).unwrap();
    a.user(
        "reply",
        json!({"id":letter,"answer":{"selected":[0,1]}}),
        vec![],
    )
    .unwrap();
    let message = &a.edit.task(id).unwrap().pending[0].text;
    assert!(message.contains("结束本轮") && message.contains("自动") && message.contains("轮询"));
}

fn dispatch_named_action(text: &str, op: &str, target: &str) -> Result<Status> {
    dispatch_named_action_in("Paper14", text, op, target)
}

fn dispatch_named_action_in(project: &str, text: &str, op: &str, target: &str) -> Result<Status> {
    let mut b = board();
    b.projects.get_mut("A").unwrap().name = project.into();
    for (key, title, parent) in [
        ("target", "待取消的草稿", ""),
        ("pronoun", "它", ""),
        ("local", "双项目", ""),
        ("with_of", "新的标题", ""),
        ("task_start", "任务计划", ""),
        ("remote", "双项目", ""),
        ("arch", "桥洞长命令", ""),
        ("follow", "桥洞后续", ""),
        ("watch", "表盘终止准备", ""),
        ("child", "桥面交付", "arch"),
        ("first", "同一个标题", ""),
        ("second", "同一个标题", ""),
        ("format", "执行，停止。重试？", ""),
    ] {
        b.tasks.insert(
            key.into(),
            Task {
                id: key.into(),
                title: title.into(),
                project: if key == "remote" { "B" } else { "A" }.into(),
                root: if parent.is_empty() { key } else { parent }.into(),
                parent: parent.into(),
                depth: if parent.is_empty() { 1 } else { 2 },
                status: if op == "iwork_retry_task" {
                    Status::Failed
                } else {
                    Status::Queued
                },
                ..Default::default()
            },
        );
    }
    let mut edit = Edit::new(&mut b, 7, new_id);
    let mut a = Application {
        edit: &mut edit,
        spaces: &NoIo,
    };
    let output = a.user("submit_idea", json!({"text":text}), vec![])?;
    let msg = output["message_id"].as_str().unwrap();
    a.edit.board.reception.current = msg.into();
    let before = a.edit.board.clone();
    let action = a.tool(
        ORCHESTRATOR,
        op,
        json!({"message_id":msg,"task":target}),
        vec![],
    );
    if action.is_err() {
        assert_eq!(a.edit.board, &before);
    } else {
        for (id, t) in &before.tasks {
            if id != target && !(op == "iwork_cancel_task" && t.parent == target) {
                assert_eq!(a.edit.task(id)?, t);
            }
        }
    }
    action?;
    Ok(a.edit.task(target)?.status)
}

#[test]
fn o7_negation_applies_to_requested_action_not_to_unrelated_instructions() {
    let cancel = |text| dispatch_named_action(text, "iwork_cancel_task", "target");
    let retry = |text| dispatch_named_action(text, "iwork_retry_task", "target");
    assert_eq!(cancel("取消 FromLocal 项目中尚未结束的「待取消的草稿」任务。只取消这一项，保留草稿文件，不要创建其他任务。").unwrap(),Status::Cancelling);
    assert_eq!(
        cancel("不要开新任务，请取消 target。").unwrap(),
        Status::Cancelling
    );
    assert_eq!(retry("重试 target，不要删除文件").unwrap(), Status::Queued);
    assert_eq!(
        retry("Please retry target, don't create a new task").unwrap(),
        Status::Queued
    );
    assert_eq!(retry("重试失败的任务").unwrap(), Status::Queued);
    assert_eq!(cancel("取消后续整理工作").unwrap(), Status::Cancelling);
    for text in [
        "请别取消 target。",
        "禁止重试或取消 target",
        "取消 target。如果出错也不要取消 target。不要创建任务。",
        "不要取消 target。",
        "别停止它",
        "Stopwatch 的实现",
        "查看「待取消的草稿」进度",
        "怎么取消任务？",
        "请问取消后能恢复吗",
        "do not cancel target",
        "取消按钮为什么是灰色？",
        "只重试，不要取消 target",
        "如果失败就取消它",
    ] {
        assert!(cancel(text).is_err(), "{text}");
    }
    for text in [
        "不要重试",
        "重试次数是多少？",
        "是否可以再试一下？",
        "只取消，不重试",
        "Don't retry target",
    ] {
        assert!(retry(text).is_err(), "{text}");
    }
}

#[test]
fn v4_migrated_task_can_choose_a_vendor_only_until_the_first_new_turn() {
    let mut b = board();
    b.tasks.insert(
        "open".into(),
        Task {
            id: "open".into(),
            root: "open".into(),
            project: "A".into(),
            migrated: true,
            vendor: "unavailable".into(),
            status: Status::Blocked,
            wait: Some(Wait::Reply),
            ..Default::default()
        },
    );
    let mut e = Edit::new(&mut b, 10, new_id);
    let mut a = Application {
        edit: &mut e,
        spaces: &NoIo,
    };
    let args = |vendor: &str| json!({"id":"open","vendor":vendor});
    assert!(a.user("set_model", args("missing"), vec![]).is_err());
    a.user("set_model", args("v"), vec![]).unwrap();
    assert_eq!(a.edit.task("open").unwrap().vendor, "v");
    let other = a.edit.board.providers["v"].clone();
    a.edit.board.providers.insert("other".into(), other);
    let msg = a.edit.message("user", "续接", vec![]);
    a.edit.interject("open", msg).unwrap();
    a.edit.start("open").unwrap();
    for _ in 0..3 {
        a.edit.run_error("open", "no session".into()).unwrap();
    }
    a.edit.retry("open").unwrap();
    assert_eq!(a.edit.task("open").unwrap().status, Status::Queued);
    assert!(a.user("set_model", args("other"), vec![]).is_err());
    a.user(
        "set_model",
        json!({"id":"open","vendor":"v","model":"example"}),
        vec![],
    )
    .unwrap();
    assert_eq!(a.edit.task("open").unwrap().model, "example");
}

#[test]
fn o6_o7_waiting_query_counts_open_questions_with_no_letter_details_or_notifications() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 12, new_id);
    let tasks = [
        ("form", Status::Active, None),
        ("running", Status::Active, None),
        ("reply", Status::Blocked, Some(Wait::Reply)),
        ("children", Status::Blocked, Some(Wait::Children)),
        ("review", Status::ReviewReady, None),
        ("notice", Status::Active, None),
        ("answered", Status::Active, None),
    ];
    for (id, status, wait) in tasks {
        e.board.tasks.insert(
            id.into(),
            Task {
                id: id.into(),
                project: "A".into(),
                status,
                wait,
                ..Default::default()
            },
        );
        if id == "children" {
            continue;
        }
        let kind = match id {
            "form" => Kind::Form,
            "review" => Kind::Review,
            "notice" => Kind::Notice,
            _ => Kind::Confirm,
        };
        let letter = e.insert_letter(
            id,
            kind,
            "private title".into(),
            json!({"text":"private body"}),
            vec![],
            "runtime",
        );
        if id == "form" {
            e.change(id).unwrap().form = letter.clone();
        }
        if id == "answered" {
            e.board.letters.get_mut(&letter).unwrap().state = LetterState::Answered;
        }
    }
    let pending = index(e.board, &json!({"status":"waiting_reply"}));
    assert_eq!(
        pending
            .iter()
            .map(|v| v["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["form", "reply", "review", "running"]
    );
    assert!(
        pending
            .iter()
            .all(|v| v.as_object().unwrap().len() == 6 && !v.to_string().contains("private"))
    );
    assert_eq!(pending[2]["status"], "review_ready");
    let children = index(e.board, &json!({"status":"waiting_children"}));
    assert_eq!(children.len(), 1);
    assert_eq!(children[0]["id"], "children");
    assert_eq!(index(e.board, &json!({"status":"blocked"})).len(), 2);
    assert_eq!(index(e.board, &json!({"status":"active"})).len(), 4);
    assert_eq!(
        index(e.board, &json!({"keyword":"form"}))[0]["status"],
        "waiting_reply"
    );
    assert_eq!(
        index(e.board, &json!({"keyword":"running"}))[0]["status"],
        "active_pending"
    );
    let key = e.board.tasks["form"].form.clone();
    e.board.letters.get_mut(&key).unwrap().state = LetterState::Answered;
    let forms = |status: &str| index(e.board, &json!({"status":status,"keyword":"form"}));
    assert_eq!(forms("")[0]["status"], "queued");
    assert_eq!(forms("queued").len(), 1);
    assert!(forms("active").is_empty());
    assert!(forms("waiting_reply").is_empty());
    e.change("form").unwrap().form.clear();
    assert_eq!(
        index(e.board, &json!({"keyword":"form"}))[0]["status"],
        "active"
    );
}

#[test]
fn o5_i5_r6_home_form_recovery_uses_the_right_idea_without_repeating_dispatch() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 9, new_id);
    let mut a = Application {
        edit: &mut e,
        spaces: &NoIo,
    };
    let current = idea(&mut a);
    a.edit.board.reception.queue.clear();
    let key=a.edit.insert_letter(ORCHESTRATOR,Kind::Form,"归属".into(),
        json!({"message":"选择归属","requestedSchema":{"properties":{"details":{"type":"string"}}}}),vec![],"runtime");
    *a.edit.form(ORCHESTRATOR).unwrap() = key.clone();
    let original = a.edit.board.ideas[&current].original.clone();
    a.edit.recover().unwrap();
    a.edit.recover().unwrap();
    assert_eq!(a.edit.board.letters[&key].state, LetterState::Pending);
    assert!(a.edit.board.reception.current.is_empty());
    let later = a
        .user("submit_idea", json!({"text":"另一个想法"}), vec![])
        .unwrap()["message_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let reply =
        json!({"id":key,"answer":{"action":"accept","fields":{"details":"原想法标记35321"}}});
    a.user("reply", reply.clone(), vec![]).unwrap();
    assert!(a.user("reply", reply, vec![]).is_err());
    assert_eq!(
        a.edit.board.reception.queue,
        [later.clone(), current.clone()]
    );
    let board = &a.edit.board;
    assert_eq!(board.ideas[&current].original, original);
    let prompt = |id: &str| iwork_app::ade::orchestrator_input(board, &board.ideas[id]);
    assert!(prompt(&current).contains("选择归属"));
    assert_eq!(prompt(&current).matches("原想法标记35321").count(), 1);
    assert!(!prompt(&later).contains("原想法标记35321"));
    assert!(board.tasks.is_empty());
}

#[test]
fn o7_explicit_action_does_not_extend_to_a_different_named_task() {
    let cancel = |text, task| dispatch_named_action(text, "iwork_cancel_task", task);
    let retry = |text, task| dispatch_named_action(text, "iwork_retry_task", task);
    let exact = "我确定现在取消 Paper14 的任务「桥洞长命令」。不要重试它，也不要改任何其他任务，尤其不要取消桥洞后续或表盘终止准备。";
    assert_eq!(
        cancel("请只取消桥洞后续，不要取消任何其他任务。", "follow").unwrap(),
        Status::Cancelling
    );
    assert!(cancel("请只取消桥洞长命令，不要取消任何其他任务。", "arch").is_err());
    assert_eq!(cancel(exact, "arch").unwrap(), Status::Cancelling);
    assert!(cancel(exact, "follow").is_err());
    assert!(cancel(exact, "watch").is_err());
    assert!(retry(exact, "arch").is_err());

    assert_eq!(
        cancel(
            "别取消「表盘终止准备」，请取消「执行，停止。重试？」。",
            "format"
        )
        .unwrap(),
        Status::Cancelling
    );
    assert_eq!(
        retry("重试桥洞长命令，不要重试桥洞后续。", "arch").unwrap(),
        Status::Queued
    );
    assert_eq!(
        retry("Please retry arch, don't retry follow or watch.", "arch").unwrap(),
        Status::Queued
    );
    assert!(retry("重试桥洞长命令，不要重试桥洞后续。", "follow").is_err());

    for (text, target) in [
        ("取消桥洞长命令，别取消桥面交付。", "arch"),
        ("取消「桥洞长命令」，不要取消它。", "arch"),
        ("取消「桥洞长命令」，不要取消「桥洞长命令」。", "arch"),
        ("取消桥洞长命令，不要取消桥洞后续或未指明的任务。", "arch"),
        ("取消桥洞长命令，不要取消同一个标题。", "arch"),
        ("取消「同一个标题」，不要取消桥洞长命令。", "first"),
        ("能否取消桥洞长命令？不要取消桥洞后续。", "arch"),
        ("取消它，但不要取消桥洞后续。", "arch"),
    ] {
        assert!(cancel(text, target).is_err(), "{text}");
    }
}

#[test]
fn o7_reverse_order_exclusions_and_project_qualified_targets() {
    let cancel = |text, task| dispatch_named_action_in("Paper15", text, "iwork_cancel_task", task);
    for text in [
        "请不要取消「表盘终止准备」，只取消 Paper15 的「桥洞后续」。这次明确只取消后一项，不要重试或新建。",
        "请不要取消「表盘终止准备」，只取消 Paper15 的「桥洞后续」。",
        "不要取消表盘终止准备。请现在取消 Paper15 的任务「桥洞后续」。",
        "不要取消 Paper15 的『表盘终止准备』，取消 Paper15 项目的桥洞后续。",
        "请取消 Paper15的桥洞后续，不要取消表盘终止准备。",
    ] {
        assert_eq!(
            cancel(text, "follow").unwrap(),
            Status::Cancelling,
            "{text}"
        );
        for other in ["arch", "watch", "first"] {
            assert!(cancel(text, other).is_err(), "{text}: {other}");
        }
    }
    let retry = |text, task| dispatch_named_action_in("Paper15", text, "iwork_retry_task", task);
    for text in [
        "不要重试表盘终止准备，只重试「Paper15」的「新的标题」。",
        "只重试 Paper15 的新的标题，不要重试桥洞后续。",
    ] {
        assert_eq!(retry(text, "with_of").unwrap(), Status::Queued);
        assert!(retry(text, "follow").is_err());
    }
    assert_eq!(
        retry(
            "只重试 Paper15 的任务计划，不要重试桥洞后续。",
            "task_start"
        )
        .unwrap(),
        Status::Queued
    );
    let same = "重试 B 的「双项目」，不要重试 Paper15 的「双项目」。";
    assert_eq!(retry(same, "remote").unwrap(), Status::Queued);
    assert!(retry(same, "local").is_err());
    for (text, task) in [
        ("只取消 Paper15 的「双项目」。", "remote"),
        ("取消 Paper15 的「同一个标题」。", "first"),
        ("取消未知项目的「双项目」。", "remote"),
        ("取消 Paper15 的「桥洞后续」。只取消后一项。", "watch"),
        (
            "不要取消 Paper15 的桥面交付，只取消 Paper15 的「桥洞长命令」。",
            "arch",
        ),
        (
            "请不要取消「表盘终止准备」，只取消 Paper15 的「表盘终止准备」。",
            "watch",
        ),
    ] {
        assert!(cancel(text, task).is_err(), "{text}: {task}");
    }
}
