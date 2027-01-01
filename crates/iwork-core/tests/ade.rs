//! 独立描述任务、信件、调度、交付的可见行为。
use iwork_core::ade::*;
use iwork_domain::ade::*;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};
fn next() -> String {
    static ID: AtomicUsize = AtomicUsize::new(0);
    format!("{:08}", ID.fetch_add(1, Ordering::Relaxed))
}
fn board() -> Board {
    let mut board = Board::default();
    board.settings.vendor = "a".into();
    for id in ["a", "b"] {
        board.providers.insert(
            id.into(),
            Provider {
                id: id.into(),
                available: true,
                ..Default::default()
            },
        );
        board.projects.insert(
            id.into(),
            Project {
                id: id.into(),
                name: id.into(),
                ..Default::default()
            },
        );
    }
    board
}
fn draft() -> Draft {
    Draft {
        project: "a".into(),
        goal: "可重复构建".into(),
        title: "构建".into(),
        reason: "拆分验证".into(),
        ..Default::default()
    }
}
fn plan(e: &Edit, parent: &str, d: Draft) -> Result<Vec<Task>> {
    e.plan(
        Origin {
            creator: "user",
            parent,
            original: None,
        },
        vec![d],
    )
}
fn spawn(e: &mut Edit, parent: &str) -> Id {
    let tasks = plan(e, parent, draft()).unwrap();
    e.create(tasks).unwrap().pop().unwrap()
}
fn active(e: &mut Edit) -> Id {
    let id = spawn(e, "");
    e.start(&id).unwrap();
    id
}
fn delivery() -> Value {
    json!({"conclusion":"验证完毕","verify":"运行测试","remaining":"无"})
}
fn deliver(e: &mut Edit, id: &str) {
    e.submit(id, &delivery(), vec![]).unwrap();
    e.end_turn(id).unwrap();
    assert_eq!(e.task(id).unwrap().status, Status::Validating);
}
fn answer(action: &str) -> Answer {
    Answer {
        action: action.into(),
        ..Default::default()
    }
}
fn confirm() -> Value {
    json!({"kind":"confirm","title":"发布吗","question":"是否发布","situation":"测试完成","impact":"暂停发布"})
}

#[test]
fn t3_t4_depth_five_and_minimal_inheritance() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 0, next);
    e.board.projects.get_mut("a").unwrap().vendor = "b".into();
    let mut id = active(&mut e);
    e.system(&id, "只属于父任务的内容").unwrap();
    for depth in 2..=MAX_DEPTH {
        id = spawn(&mut e, &id);
        let t = e.task(&id).unwrap();
        assert_eq!(t.depth, depth);
        assert_eq!(t.vendor, "b");
        assert!(!input_text(&t.pending).contains("只属于"));
    }
    assert!(plan(&e, &id, draft()).is_err());
}
#[test]
fn t6_t7_i5_ten_topics_return_in_one_message_and_reply_only_once() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 1, next);
    let id = active(&mut e);
    let topics:Vec<_>=(0..10).map(|i|json!({"title":format!("模块{i}"),"goal":"给出结论","background":"背景","write_code":false})).collect();
    let letter = e
        .send(
            &id,
            json!({"kind":"topics","title":"一次拆分","description":"分工","topics":topics}),
            vec![],
        )
        .unwrap();
    assert!(e.submit(&id, &delivery(), vec![]).is_err());
    e.end_turn(&id).unwrap();
    assert_eq!(e.task(&id).unwrap().wait, Some(Wait::Reply));
    let answer = Answer {
        selected: (0..10).collect(),
        ..Default::default()
    };
    let ids = e.reply(&letter, answer.clone()).unwrap().spawned;
    assert_eq!(ids.len(), 10);
    assert_eq!(e.reply(&letter, answer).unwrap_err().code, Code::Conflict);
    e.start(&id).unwrap();
    e.end_turn(&id).unwrap();
    assert_eq!(e.task(&id).unwrap().wait, Some(Wait::Children));
    for child in &ids {
        e.start(child).unwrap();
        deliver(&mut e, child);
        e.passed(child, Evidence::default()).unwrap();
    }
    let p = e.task(&id).unwrap();
    assert_eq!(p.status, Status::Queued);
    assert_eq!(p.pending.len(), 1);
    for child in ids {
        assert!(p.pending[0].text.contains(&child))
    }
}
#[test]
fn r1_i4_reject_invalid_batch_and_letter_without_side_effects() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 1, next);
    let root = active(&mut e);
    let mut invalid = draft();
    invalid.goal = String::new();
    assert!(
        e.plan(
            Origin {
                creator: "agent",
                parent: &root,
                original: None
            },
            vec![draft(), invalid]
        )
        .is_err()
    );
    assert_eq!(e.board.tasks.len(), 1);
    for key in ["title", "situation", "question", "impact"] {
        let mut body = confirm();
        body.as_object_mut().unwrap().remove(key);
        assert!(
            e.send(&root, body, vec![])
                .unwrap_err()
                .message
                .contains(key)
        )
    }
    assert!(e.board.letters.is_empty());
    let other = active(&mut e);
    let letter = e.send(&root, confirm(), vec![]).unwrap();
    assert!(e.withdraw(&other, &letter).is_err());
    e.withdraw(&root, &letter).unwrap();
    assert!(e.reply(&letter, answer("yes")).is_err());
}
#[test]
fn i2_i6_i7_multiple_answers_are_batched_and_notices_never_block() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 5, next);
    let root = active(&mut e);
    let notice = e
        .send(
            &root,
            json!({"kind":"notice","title":"发布记录","text":"已交接"}),
            vec![],
        )
        .unwrap();
    assert!(!pending(e.board, &root));
    assert!(e.reply(&notice, answer("yes")).is_err());
    e.read(&notice).unwrap();
    let l1 = e.send(&root, confirm(), vec![]).unwrap();
    let l2=e.send(&root,json!({"kind":"choice","title":"选哪个","situation":"选格式","impact":"等候",
        "options":[{"name":"甲","effect":"快","cost":"大"},{"name":"乙","effect":"慢","cost":"小"}],"recommendation":"乙","rationale":"省资源"}),vec![]).unwrap();
    e.end_turn(&root).unwrap();
    e.reply(&l1, answer("yes")).unwrap();
    e.reply(
        &l2,
        Answer {
            selected: vec![1],
            ..Default::default()
        },
    )
    .unwrap();
    e.start(&root).unwrap();
    let m = input_text(&e.task(&root).unwrap().inflight);
    assert!(m.contains("发布吗") && m.contains('乙'));
    assert_eq!(e.board.letters.len(), 3);
}
#[test]
fn t8_t9_third_failure_blocks_and_failed_landing_keeps_review_ready() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 2, next);
    let id = active(&mut e);
    e.change(&id).unwrap().write_code = true;
    for n in 0..3 {
        if n > 0 {
            e.start(&id).unwrap();
        }
        deliver(&mut e, &id);
        e.failed_check(&id, "conflict src/a").unwrap();
    }
    let confirm = e.board.letters.values().next().unwrap();
    assert_eq!(confirm.source, "check");
    e.reply(&confirm.id.clone(), answer("yes")).unwrap();
    assert_eq!(e.task(&id).unwrap().check_failures, 0);
    e.start(&id).unwrap();
    deliver(&mut e, &id);
    e.passed(&id, Evidence::default()).unwrap();
    let letter = e
        .board
        .letters
        .values()
        .find(|l| l.kind == Kind::Review)
        .unwrap();
    let key = letter.id.clone();
    assert!(e.reply(&key, answer("return")).is_err());
    assert!(e.reply(&key, answer("merge")).unwrap().merge);
    e.landed(&id, Err(Fault::conflict("用户工作副本有改动")))
        .unwrap();
    assert_eq!(e.task(&id).unwrap().status, Status::ReviewReady);
    assert_eq!(
        e.board
            .letters
            .values()
            .filter(|l| l.kind == Kind::Review)
            .count(),
        2
    );
}
#[test]
fn r3_r4_woken_task_precedes_new_and_forms_return_slots() {
    let mut b = board();
    b.settings.parallel = 1;
    let mut e = Edit::new(&mut b, 1, next);
    let id = active(&mut e);
    let newer = spawn(&mut e, "");
    let busy = BTreeSet::from([id.clone()]);
    assert_eq!(next_work(e.board, &busy), None);
    let letter = e.send(&id, confirm(), vec![]).unwrap();
    e.end_turn(&id).unwrap();
    let free = BTreeSet::new();
    assert_eq!(next_work(e.board, &free), Some(Work::Run(newer)));
    e.now = 9;
    e.reply(&letter, answer("yes")).unwrap();
    assert_eq!(next_work(e.board, &free), Some(Work::Run(id)));
}
#[test]
fn t10_t11_prerequisite_failure_and_cancellation_keep_finished_children() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 3, next);
    let id = active(&mut e);
    let child = spawn(&mut e, &id);
    let mut cross = draft();
    cross.project = "b".into();
    let other = e.create(plan(&e, &id, cross).unwrap()).unwrap().remove(0);
    e.start(&other).unwrap();
    deliver(&mut e, &other);
    e.passed(&other, Evidence::default()).unwrap();
    assert_eq!(e.task(&other).unwrap().status, Status::ReviewReady);
    e.start(&child).unwrap();
    for n in 0..=RETRIES {
        if n > 0 {
            e.start(&child).unwrap();
        }
        e.run_error(&child, "运行失败".into()).unwrap();
    }
    assert_eq!(e.task(&child).unwrap().status, Status::Failed);
    assert_eq!(e.cancel(&id).unwrap().len(), 2);
    assert!(!pending(e.board, &other));
    e.stopped(&id).unwrap();
    assert!(e.retry(&child).is_err());
}
#[test]
fn i3_recovery_is_idempotent_and_never_auto_replays_inflight() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 4, next);
    let id = active(&mut e);
    e.recover().unwrap();
    e.recover().unwrap();
    assert_eq!(e.board.letters.len(), 1);
    assert!(e.task(&id).unwrap().inflight.is_empty());
    let letter = e.board.letters.keys().next().unwrap().clone();
    e.reply(&letter, answer("continue")).unwrap();
    assert_eq!(e.task(&id).unwrap().pending.len(), 1);
}

#[test]
fn r4_r6_invalid_vendor_form_never_spends_a_reply_or_a_slot() {
    let mut b = board();
    b.settings.parallel = 1;
    let mut e = Edit::new(&mut b, 3, next);
    let id = active(&mut e);
    let second = spawn(&mut e, "");
    let body = json!({"message":"给出尺寸","requestedSchema":{"type":"object","properties":{
        "color":{"type":"string","oneOf":[{"const":"red","title":"红色"}]},
        "size":{"type":"integer","minimum":1,"maximum":4},
        "features":{"type":"array","items":{"enum":["A","B"]},"minItems":1,"maxItems":2},
        "ok":{"type":"boolean"},
        "name":{"type":"string","minLength":1,"maxLength":3}
    },"required":["color","size","name","features","ok"]}});
    let key = e.insert_letter(&id, Kind::Form, "给出尺寸".into(), body, vec![], "runtime");
    e.change(&id).unwrap().form = key.clone();
    let valid = json!({"color":"red","size":2,"features":["A","B"],"ok":false,"name":"示例"});
    let mut reply = answer("accept");
    for (k, v) in [
        ("size", json!(0)),
        ("size", json!(1.5)),
        ("color", json!("blue")),
        ("features", json!([])),
        ("features", json!(["A", "A"])),
        ("ok", json!("false")),
        ("name", json!("")),
        ("extra", json!(1)),
    ] {
        reply.fields = valid.clone();
        reply.fields[k] = v;
        assert!(
            e.reply(&key, reply.clone()).is_err(),
            "无效答案未被拦截 {k}"
        );
        assert_eq!(e.board.letters[&key].state, LetterState::Pending);
    }
    assert_eq!(
        next_work(e.board, &BTreeSet::new()),
        Some(Work::Run(second.clone()))
    );
    e.interject(&id, e.message("user", "补充", vec![])).unwrap();
    assert_eq!(e.task(&id).unwrap().pending[0].text, "补充");
    reply.fields = valid.clone();
    let effect = e.reply(&key, reply.clone()).unwrap();
    assert_eq!(effect.form.unwrap()["content"], valid);
    assert!(e.reply(&key, reply).is_err());
    assert!(next_work(e.board, &BTreeSet::from([second])).is_none());
    assert_eq!(
        next_work(e.board, &BTreeSet::new()),
        Some(Work::ResumeForm(id))
    );
}

#[test]
fn r6_orchestrator_questions_are_bound_and_recovered_without_inventing_tasks() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 3, next);
    let id = e.insert_letter(
        ORCHESTRATOR,
        Kind::Form,
        "是否继续".into(),
        json!({"requestedSchema":{"properties":{}}}),
        vec![],
        "runtime",
    );
    *e.form(ORCHESTRATOR).unwrap() = id.clone();
    assert_eq!(
        e.reply(&id, answer("decline")).unwrap().form.unwrap()["action"],
        "decline"
    );
    let second = e.insert_letter(
        ORCHESTRATOR,
        Kind::Form,
        "选择".into(),
        json!({}),
        vec![],
        "runtime",
    );
    *e.form(ORCHESTRATOR).unwrap() = second.clone();
    e.recover().unwrap();
    assert_eq!(e.board.letters[&second].state, LetterState::Withdrawn);
    assert_eq!(e.board.letters[&id].state, LetterState::Answered);
    assert!(e.board.tasks.is_empty());
}

#[test]
fn i3_child_return_cannot_answer_a_restart_letter_or_duplicate_a_wake() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 4, next);
    let root = active(&mut e);
    let child = spawn(&mut e, &root);
    e.start(&child).unwrap();
    deliver(&mut e, &child);
    e.recover().unwrap();
    let resume = e
        .board
        .letters
        .values()
        .find(|l| l.kind == Kind::Resume)
        .unwrap()
        .id
        .clone();
    e.passed(&child, Evidence::default()).unwrap();
    assert_eq!(e.task(&root).unwrap().status, Status::Blocked);
    assert!(next_work(e.board, &BTreeSet::new()).is_none());
    assert_eq!(e.board.letters[&resume].state, LetterState::Pending);
    let m = e.message("user", "继续上次任务", vec![]);
    e.interject(&root, m).unwrap();
    assert_eq!(e.board.letters[&resume].state, LetterState::Withdrawn);
    assert!(e.reply(&resume, answer("abandon")).is_err());
    assert_eq!(
        next_work(e.board, &BTreeSet::new()),
        Some(Work::Run(root.clone()))
    );
    e.start(&root).unwrap();
    assert_eq!(
        input_text(&e.task(&root).unwrap().inflight)
            .matches("子任务结果")
            .count(),
        1
    );
}

#[test]
fn i5_retry_does_not_execute_the_same_reply_as_another_new_input() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 4, next);
    let root = active(&mut e);
    let key = e.send(&root, confirm(), vec![]).unwrap();
    e.end_turn(&root).unwrap();
    e.reply(
        &key,
        Answer {
            text: "核对 CODE-081".into(),
            ..Default::default()
        },
    )
    .unwrap();
    e.start(&root).unwrap();
    e.change(&root).unwrap().session = "live".into();
    let sent = e.task(&root).unwrap().inflight[0].id.clone();
    e.run_error(&root, "连接丢失".into()).unwrap();
    e.start(&root).unwrap();
    assert!(e.task(&root).unwrap().inflight.iter().all(|m| m.id != sent));
    assert_eq!(e.board.letters[&key].state, LetterState::Answered);
    assert!(e.reply(&key, answer("yes")).is_err());
}

proptest::proptest! {
    #[test]
    fn a3_r7_child_defaults_follow_the_selected_provider_despite_global_switches(
        switches in proptest::collection::vec(proptest::bool::ANY, 0..16),
        explicit_model in proptest::bool::ANY,
        explicit_effort in proptest::bool::ANY,
        fixed_project in proptest::bool::ANY,
        cross in proptest::bool::ANY,
    ) {
        let mut b = board();
        let mut e = Edit::new(&mut b, 1, next);
        let parent = active(&mut e);
        let project = if cross { "b" } else { "a" };
        let p = e.board.projects.get_mut(project).unwrap();
        if fixed_project {
            p.vendor = "b".into();
        }
        p.model = "from-project".into();
        p.effort = "deep".into();
        for choose_second in switches {
            let mut settings = e.board.settings.clone();
            settings.vendor = if choose_second { "b" } else { "a" }.into();
            e.settings(settings).unwrap();
        }
        for vendor in ["", "a", "b"] {
            let mut child = draft();
            child.project = project.into();
            child.vendor = vendor.into();
            if explicit_model { child.model = "chosen".into(); }
            if explicit_effort { child.effort = "low".into(); }
            let planned = plan(&e, &parent, child).unwrap();
            let t = &planned[0];
            let same = (vendor == "b") == fixed_project;
            proptest::prop_assert_eq!(&t.vendor, if vendor == "b" { "b" } else { "a" });
            proptest::prop_assert_eq!(&t.model, if explicit_model { "chosen" } else if same { "from-project" } else { "" });
            proptest::prop_assert_eq!(&t.effort, if explicit_effort { "low" } else if same { "deep" } else { "" });
        }
    }

    #[test]
    fn i5_r4_preparation_failure_keeps_unsent_order_across_recovery(
        first in 1usize..12,
        later in 0usize..8,
        uncertain in 0usize..4,
        interrupted in proptest::bool::ANY,
    ) {
        let mut b = board();
        let mut e = Edit::new(&mut b, 4, next);
        let id = active(&mut e);
        let messages: Vec<_> = (0..first + later + uncertain)
            .map(|i| e.message("user", format!("消息 {i}"), vec![]))
            .collect();
        let (old, unsent) = messages.split_at(uncertain);
        let task = e.change(&id).unwrap();
        task.session = "existing".into();
        task.unconfirmed = old.to_vec();
        task.inflight = unsent[..first].to_vec();
        task.pending = unsent[first..].to_vec();
        e.preparation_error(&id, "未完成本机准备".into()).unwrap();
        let task = e.task(&id).unwrap();
        proptest::prop_assert!(task.inflight.is_empty());
        proptest::prop_assert_eq!(task.pending.as_slice(), unsent);
        proptest::prop_assert_eq!(task.unconfirmed.as_slice(), old);
        if interrupted {
            e.recover().unwrap();
            let key = e.board.letters.values()
                .find(|l| l.kind == Kind::Resume).unwrap().id.clone();
            e.reply(&key, answer("continue")).unwrap();
        }
        e.start(&id).unwrap();
        let task = e.task(&id).unwrap();
        proptest::prop_assert!(task.pending.is_empty());
        proptest::prop_assert!(task.inflight.starts_with(unsent));
        proptest::prop_assert_eq!(task.unconfirmed.as_slice(), old);
        for m in &messages {
            let received = task.inflight.iter().filter(|p| p.id == m.id).count();
            proptest::prop_assert_eq!(received, usize::from(unsent.contains(m)));
        }
    }
}

#[test]
fn i3_i5_restart_distinguishes_received_inputs_from_delivery_without_evidence() {
    for observed in [false, true] {
        let mut b = board();
        let mut e = Edit::new(&mut b, 4, next);
        let id = active(&mut e);
        let key = e.send(&id, confirm(), vec![]).unwrap();
        e.end_turn(&id).unwrap();
        let file = FileRef {
            id: "file".into(),
            name: "source.txt".into(),
            ..Default::default()
        };
        e.reply(
            &key,
            Answer {
                text: "resolve-791".into(),
                files: vec![file.clone()],
                ..Default::default()
            },
        )
        .unwrap();
        e.start(&id).unwrap();
        let sent = e.task(&id).unwrap().inflight[0].clone();
        e.change(&id).unwrap().session = "established".into();
        if observed {
            e.acknowledge_input(&id).unwrap();
        }
        let new = e.message("user", "插话一", vec![]);
        e.interject(&id, new).unwrap();
        e.recover().unwrap();
        let restart = e
            .board
            .letters
            .values()
            .find(|l| l.kind == Kind::Resume)
            .unwrap()
            .id
            .clone();
        assert_eq!(e.board.letters[&key].state, LetterState::Answered);
        assert_eq!(e.task(&id).unwrap().pending.len(), 1);
        e.recover().unwrap();
        e.reply(&restart, answer("continue")).unwrap();
        e.start(&id).unwrap();
        let t = e.task(&id).unwrap();
        assert!(!t.inflight.iter().any(|m| m.id == sent.id));
        let prompt = turn_input(t);
        assert_eq!(
            prompt.matches("resolve-791").count(),
            usize::from(!observed)
        );
        assert_eq!(prompt.matches("插话一").count(), 1);
        assert!(prompt.contains("先核对"));
        if !observed {
            assert_eq!(t.unconfirmed, vec![sent]);
            assert_eq!(t.unconfirmed[0].files, vec![file]);
        }
        e.acknowledge_input(&id).unwrap();
        e.recover().unwrap();
        assert!(e.task(&id).unwrap().unconfirmed.is_empty());
    }
}

#[test]
fn r3_r4_resume_by_answer_time_even_when_oldest_form_replies_last() {
    let mut b = board();
    b.settings.parallel = 1;
    let mut e = Edit::new(&mut b, 1, next);
    let mut forms = vec![];
    for time in 1..=2 {
        e.now = time;
        let id = active(&mut e);
        let question = e.insert_letter(
            &id,
            Kind::Form,
            "问卷".into(),
            json!({"requestedSchema":{"type":"object","properties":{}}}),
            vec![],
            "runtime",
        );
        *e.form(&id).unwrap() = question.clone();
        forms.push((id, question));
    }
    let busy = active(&mut e);
    let _fresh = spawn(&mut e, "");
    for (_, key) in forms.iter().rev() {
        e.now += 10;
        e.reply(key, answer("decline")).unwrap();
        assert_eq!(next_work(e.board, &BTreeSet::from([busy.clone()])), None);
    }
    assert_eq!(
        next_work(e.board, &BTreeSet::new()),
        Some(Work::ResumeForm(forms[1].0.clone()))
    );
    assert_eq!(e.task(&forms[0].0).unwrap().queued_at, e.now);
}

#[test]
fn r3_next_turn_rejoins_at_the_tail_of_the_ready_queue() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 1, next);
    let first = active(&mut e);
    e.now = 2;
    let second = active(&mut e);
    e.system(&first, "稍后处理").unwrap();
    e.system(&second, "先处理").unwrap();
    e.now = 3;
    e.end_turn(&second).unwrap();
    e.now = 4;
    e.end_turn(&first).unwrap();
    assert_eq!(
        next_work(e.board, &BTreeSet::new()),
        Some(Work::Run(second))
    );
}

#[test]
fn r4_r6_recover_a_form_answer_waiting_for_a_slot_once() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 4, next);
    let id = active(&mut e);
    e.acknowledge_input(&id).unwrap();
    let key = e.insert_letter(
        &id,
        Kind::Form,
        "发布区域".into(),
        json!({"requestedSchema":{"type":"object","properties":{"region":{"type":"string"}}}}),
        vec![],
        "runtime",
    );
    *e.form(&id).unwrap() = key.clone();
    e.reply(
        &key,
        Answer {
            action: "accept".into(),
            fields: json!({"region":"西南"}),
            ..Default::default()
        },
    )
    .unwrap();
    e.recover().unwrap();
    assert!(e.task(&id).unwrap().form.is_empty());
    assert_eq!(e.board.letters[&key].state, LetterState::Answered);
    let restart = e
        .board
        .letters
        .values()
        .find(|l| l.kind == Kind::Resume)
        .unwrap()
        .id
        .clone();
    e.reply(&restart, answer("continue")).unwrap();
    e.start(&id).unwrap();
    let prompt = turn_input(e.task(&id).unwrap());
    assert_eq!(prompt.matches("西南").count(), 1);
    e.end_turn(&id).unwrap();
    assert!(e.task(&id).unwrap().unconfirmed.is_empty());
}

#[test]
fn r6_optional_choices_need_content_or_an_explicit_decline() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 1, next);
    let id = active(&mut e);
    let key = e.insert_letter(
        &id,
        Kind::Form,
        "手册语言".into(),
        json!({"requestedSchema":{"type":"object","properties":{
            "language":{"type":"string","enum":["zh","en"]},
            "extra":{"type":"string"},
            "list":{"type":"array","items":{"enum":["one","two"]}},
            "optional":{"type":"boolean"},"copies":{"type":"integer"}
        }}}),
        vec![],
        "runtime",
    );
    *e.form(&id).unwrap() = key.clone();
    for fields in [
        json!({}),
        json!({"extra":"   "}),
        json!({"list":[]}),
        json!({"extra":"", "list":[]}),
    ] {
        assert!(
            e.reply(
                &key,
                Answer {
                    fields,
                    ..answer("accept")
                }
            )
            .is_err()
        );
        assert_eq!(e.board.letters[&key].state, LetterState::Pending);
    }
    for fields in [
        json!({"copies":0}),
        json!({"optional":false}),
        json!({"extra":"French"}),
        json!({"language":"zh"}),
    ] {
        let mut variant = e.board.clone();
        let mut edit = Edit::new(&mut variant, 2, next);
        let result = edit
            .reply(
                &key,
                Answer {
                    fields: fields.clone(),
                    ..answer("accept")
                },
            )
            .unwrap();
        assert_eq!(result.form.unwrap()["content"], fields);
    }
    let declined = e.reply(&key, answer("decline")).unwrap();
    assert_eq!(declined.form.unwrap()["action"], "decline");
}

#[test]
fn t7_ac10_interrupted_checks_are_not_replayed_from_persisted_state() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 4, next);
    let id = active(&mut e);
    deliver(&mut e, &id);
    let mut persisted = serde_json::to_value(&*e.board).unwrap();
    persisted["tasks"][&id]["validation"] = json!("running");
    let mut copy: Board = serde_json::from_value(persisted).unwrap();
    let mut restarted = Edit::new(&mut copy, 5, next);
    restarted.recover().unwrap();
    restarted.recover().unwrap();
    assert_eq!(restarted.task(&id).unwrap().status, Status::Queued);
    assert_eq!(restarted.task(&id).unwrap().check_failures, 1);
    let t = restarted.task(&id).unwrap();
    assert_eq!(t.pending.len(), 1);
    assert!(t.pending[0].text.contains("中断"));
    assert_ne!(
        next_work(restarted.board, &BTreeSet::new()),
        Some(Work::Check(id))
    );
}

fn checked_report() -> Evidence {
    Evidence {
        revision: "proof".into(),
        checks: "通过".into(),
        changes: "1 个文件".into(),
        diff: None,
        check_log: None,
    }
}

#[test]
fn t9_ac10_target_landing_reconciles_both_sides_of_the_commit_boundary() {
    for incorporated in [Some(true), Some(false), None] {
        let mut b = board();
        let mut e = Edit::new(&mut b, 4, next);
        let id = active(&mut e);
        e.change(&id).unwrap().write_code = true;
        deliver(&mut e, &id);
        e.begin_check(&id).unwrap();
        assert!(e.prepare_merge(&id, checked_report()).is_err());
        e.passed(&id, checked_report()).unwrap();
        let letter = e.board.letters.values().next().unwrap().id.clone();
        e.reply(&letter, answer("merge")).unwrap();
        e.begin_check(&id).unwrap();
        assert!(e.begin_check(&id).is_err());
        e.prepare_merge(&id, checked_report()).unwrap();
        let serialized = serde_json::to_vec(&*e.board).unwrap();
        let mut copy: Board = serde_json::from_slice(&serialized).unwrap();
        let mut e = Edit::new(&mut copy, 5, next);
        e.recover().unwrap();
        e.reconcile_merge(
            &id,
            incorporated.ok_or_else(|| Fault::unavailable("项目不可用")),
        )
        .unwrap();
        assert!(e.reconcile_merge(&id, Ok(true)).is_err());
        e.recover().unwrap();
        let t = e.task(&id).unwrap();
        assert!(!t.merging && t.validation.is_none());
        assert_eq!(t.workspace.merged, incorporated == Some(true));
        if incorporated == Some(true) {
            assert_eq!(t.status, Status::Completed);
            assert!(!pending(e.board, &id));
            assert_eq!(e.board.deliveries[&t.delivery].revision, "proof");
        } else {
            assert_eq!(t.status, Status::ReviewReady);
            let pending = e
                .board
                .letters
                .values()
                .filter(|l| l.state == LetterState::Pending)
                .collect::<Vec<_>>();
            assert_eq!(pending.len(), 1);
            assert!(
                pending[0].body["failure"]
                    .as_str()
                    .unwrap()
                    .contains("中断")
            );
        }
        assert!(next_work(e.board, &BTreeSet::new()).is_none());
    }
}

#[test]
fn t7_ac10_interrupted_integration_returns_one_result_only_after_confirmation_by_the_provider() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 1, next);
    let parent = active(&mut e);
    let child = spawn(&mut e, &parent);
    e.change(&child).unwrap().write_code = true;
    e.end_turn(&parent).unwrap();
    e.start(&child).unwrap();
    deliver(&mut e, &child);
    e.begin_check(&child).unwrap();
    assert!(e.prepare_merge(&child, Evidence::default()).is_err());
    e.prepare_merge(&child, checked_report()).unwrap();
    assert!(e.task(&parent).unwrap().pending.is_empty());
    e.recover().unwrap();
    e.reconcile_merge(&child, Ok(true)).unwrap();
    e.recover().unwrap();
    assert_eq!(e.task(&child).unwrap().status, Status::Completed);
    assert!(e.task(&child).unwrap().workspace.merged);
    let p = e.task(&parent).unwrap();
    assert_eq!(p.status, Status::Queued);
    assert_eq!(p.pending.len(), 1);
    assert!(p.pending[0].text.contains("1 个文件"));
}

#[test]
fn t9_ac10_check_interrupted_after_user_selection_requires_a_new_decision() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 1, next);
    let id = active(&mut e);
    e.change(&id).unwrap().write_code = true;
    deliver(&mut e, &id);
    e.passed(&id, checked_report()).unwrap();
    let letter = e.board.letters.values().next().unwrap().id.clone();
    e.reply(&letter, answer("merge")).unwrap();
    e.begin_check(&id).unwrap();
    e.recover().unwrap();
    e.recover().unwrap();
    assert_eq!(e.task(&id).unwrap().status, Status::ReviewReady);
    assert!(!e.task(&id).unwrap().merging);
    assert_eq!(e.board.letters.len(), 2);
    assert_eq!(e.board.letters[&letter].state, LetterState::Answered);
    assert!(next_work(e.board, &BTreeSet::new()).is_none());
}

#[test]
fn t13_t7_new_input_never_silently_discards_a_successful_delivery() {
    // 插话可能在同回合提交之前、提交之后或检查期间到达。
    for when in 0..3 {
        let mut b = board();
        let mut e = Edit::new(&mut b, 8, next);
        let id = active(&mut e);
        let input = e.message("user", "补充说明", vec![]);
        if when == 0 {
            e.interject(&id, input.clone()).unwrap();
        }
        let first = e.submit(&id, &delivery(), vec![]).unwrap();
        if when == 1 {
            e.interject(&id, input.clone()).unwrap();
        }
        e.end_turn(&id).unwrap();
        assert_eq!(e.task(&id).unwrap().status, Status::Validating);
        e.begin_check(&id).unwrap();
        if when == 2 {
            e.interject(&id, input.clone()).unwrap();
        }
        let evidence = Evidence {
            checks: "校验通过".into(),
            ..Default::default()
        };
        e.passed(&id, evidence).unwrap();
        let t = e.task(&id).unwrap();
        assert_eq!(t.status, Status::Queued);
        assert_eq!(t.check_failures, 0);
        assert_eq!(t.pending.iter().filter(|m| m.id == input.id).count(), 1);
        assert!(t.pending.iter().any(|m| m.role == "system"
            && m.text.contains("第 1 次交付")
            && m.text.contains("重新提交")));
        let saved = &e.board.deliveries[&first];
        assert_eq!(saved.outcome, "superseded");
        assert_eq!(saved.checks, "校验通过");
        assert!(e.board.letters.is_empty());
        e.start(&id).unwrap();
        e.end_turn(&id).unwrap();
        let reminder = input_text(&e.task(&id).unwrap().pending);
        assert!(!reminder.contains("尚未收到交付"));
        assert!(reminder.contains("新的交付"));
        e.start(&id).unwrap();
        deliver(&mut e, &id);
        e.passed(&id, Evidence::default()).unwrap();
        assert_eq!(e.task(&id).unwrap().status, Status::ReviewReady);
        assert_eq!(e.board.deliveries.len(), 2);
        assert_eq!(e.board.letters.len(), 1);
        assert_ne!(e.task(&id).unwrap().delivery, first);
    }
}

fn interrupted_choice(e: &mut Edit<'_>) -> (Id, Id, Id) {
    let task = active(e);
    e.acknowledge_input(&task).unwrap();
    let body = json!({"message":"图案","requestedSchema":{"type":"object","properties":{
        "symbol":{"type":"string","oneOf":[{"const":"moon","title":"月牙"},{"const":"shade","title":"阳伞"}]},
        "pinned":{"type":"boolean"},
        "zones":{"type":"array","items":{"enum":["north","south"]}}
    },"required":["symbol"]}});
    let question = e.insert_letter(
        &task,
        Kind::Form,
        "图案".into(),
        body.clone(),
        vec![],
        "runtime",
    );
    *e.form(&task).unwrap() = question.clone();
    e.recover().unwrap();
    e.recover().unwrap();
    assert_eq!(e.board.letters[&question].body, body);
    assert_eq!(e.board.letters[&question].state, LetterState::Pending);
    assert!(e.task(&task).unwrap().form.is_empty());
    assert_eq!(e.task(&task).unwrap().status, Status::Blocked);
    let resume: Vec<_> = e
        .board
        .letters
        .values()
        .filter(|l| l.kind == Kind::Resume)
        .collect();
    assert_eq!(resume.len(), 1);
    (task, question, resume[0].id.clone())
}

#[test]
fn i3_i5_r6_unanswered_original_form_survives_recovery_and_wakes_once() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 9, next);
    let (task, question, resume) = interrupted_choice(&mut e);
    let invalid = Answer {
        fields: json!({"symbol":"fake"}),
        ..answer("accept")
    };
    assert!(e.reply(&question, invalid).is_err());
    assert_eq!(e.board.letters[&question].state, LetterState::Pending);
    let choice = Answer {
        fields: json!({"symbol":"moon","pinned":false,"zones":["north","south"]}),
        ..answer("accept")
    };
    assert!(e.reply(&question, choice.clone()).unwrap().form.is_none());
    assert!(e.reply(&question, choice.clone()).is_err());
    assert_eq!(e.board.letters[&question].answer, Some(choice));
    assert_eq!(e.board.letters[&resume].state, LetterState::Withdrawn);
    assert_eq!(e.task(&task).unwrap().status, Status::Queued);
    e.recover().unwrap();
    e.start(&task).unwrap();
    let text = turn_input(e.task(&task).unwrap());
    assert!(text.contains(&question));
    assert!(text.contains("月牙") && text.contains("阳伞"));
    assert!(text.contains(r#""zones":["north","south"]"#));
    assert!(text.contains(r#""pinned":false"#));
    assert_eq!(text.matches(r#""symbol":"moon""#).count(), 1);
    assert!(!pending(e.board, &task));
}

#[test]
fn i3_r6_continue_cannot_answer_the_original_form_or_allow_premature_delivery() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 9, next);
    let (task, question, resume) = interrupted_choice(&mut e);
    e.reply(&resume, answer("continue")).unwrap();
    e.start(&task).unwrap();
    assert!(pending(e.board, &task));
    assert!(e.board.letters[&question].answer.is_none());
    assert!(e.submit(&task, &delivery(), vec![]).is_err());
    e.end_turn(&task).unwrap();
    assert_eq!(e.task(&task).unwrap().wait, Some(Wait::Reply));
    assert!(
        e.reply(&question, answer("decline"))
            .unwrap()
            .form
            .is_none()
    );
    e.start(&task).unwrap();
    assert!(turn_input(e.task(&task).unwrap()).contains(r#""action":"decline""#));
}

#[test]
fn i3_r6_abandon_withdraws_the_unanswered_original_form() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 9, next);
    let (task, question, resume) = interrupted_choice(&mut e);
    e.reply(&resume, answer("abandon")).unwrap();
    assert_eq!(e.board.letters[&question].state, LetterState::Withdrawn);
    assert!(e.reply(&question, answer("decline")).is_err());
    assert_eq!(e.task(&task).unwrap().status, Status::Cancelling);
}

#[test]
fn r6_reissued_form_reuses_only_the_same_tasks_unanswered_letter() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 9, next);
    let (task, question, resume) = interrupted_choice(&mut e);
    let original = e.board.letters[&question].body.clone();
    let other = active(&mut e);
    e.ask_form(&other, original.clone()).unwrap();
    assert_ne!(e.task(&other).unwrap().form, question);
    e.reply(&resume, answer("continue")).unwrap();
    e.start(&task).unwrap();
    let count = e.board.letters.len();
    e.ask_form(&task, original.clone()).unwrap();
    assert_eq!(e.board.letters.len(), count);
    assert_eq!(e.task(&task).unwrap().form, question);
    assert!(e.ask_form(&task, original).is_err());
    let choice = Answer {
        fields: json!({"symbol":"shade"}),
        ..answer("accept")
    };
    assert_eq!(
        e.reply(&question, choice).unwrap().form.unwrap(),
        json!({"action":"accept","content":{"symbol":"shade"}})
    );
    assert!(e.task(&task).unwrap().pending.is_empty());
}

#[test]
fn t7_i9_large_log_reaches_review_and_history_but_not_the_attachment_list() {
    for landing in [false, true] {
        let mut b = board();
        let mut e = Edit::new(&mut b, 1, next);
        let id = active(&mut e);
        e.change(&id).unwrap().write_code = true;
        deliver(&mut e, &id);
        let key = e.task(&id).unwrap().delivery.clone();
        let file = FileRef {
            id: "abc".into(),
            sha256: "abc".into(),
            size: 90000,
            name: "checks.log".into(),
            mime: "text/plain".into(),
        };
        let mut report = checked_report();
        // 新字段不影响早期不带制品的事件回读和逐字节重序列化。
        let prior = serde_json::to_vec(&e.board.deliveries[&key]).unwrap();
        let old: Delivery = serde_json::from_slice(&prior).unwrap();
        assert_eq!(old.check_log, None);
        assert!(!String::from_utf8_lossy(&prior).contains("check_log"));
        assert_eq!(serde_json::to_vec(&old).unwrap(), prior);
        report.check_log = Some(file.clone());
        assert!(e.rejected_check(&id, report.clone()).is_err());
        e.begin_check(&id).unwrap();
        if landing {
            e.passed(&id, report.clone()).unwrap();
            let letter = e.board.letters.values().next().unwrap();
            assert_eq!(letter.body["check_log"], json!(file));
            assert!(letter.files.is_empty());
            let l = letter.id.clone();
            e.reply(&l, answer("merge")).unwrap();
            e.begin_check(&id).unwrap();
        }
        report.checks = "check-2 failed".into();
        let mut replacement = file.clone();
        replacement.sha256 = "def".into();
        replacement.id = "def".into();
        report.check_log = Some(replacement.clone());
        e.rejected_check(&id, report.clone()).unwrap();
        assert!(e.rejected_check(&id, report).is_err());
        let mut copy: Board =
            serde_json::from_slice(&serde_json::to_vec(&*e.board).unwrap()).unwrap();
        let mut e = Edit::new(&mut copy, 2, next);
        e.recover().unwrap();
        let d = &e.board.deliveries[&key];
        assert_eq!(d.check_log.as_ref(), Some(&replacement));
        assert_eq!(d.checks, "check-2 failed");
        assert!(d.files.is_empty());
        let t = e.task(&id).unwrap();
        assert!(!t.merging && !t.workspace.merged && t.validation.is_none());
        if landing {
            assert_eq!(t.status, Status::ReviewReady);
            let letters = e.board.letters.values().collect::<Vec<_>>();
            assert_eq!(letters.len(), 2);
            assert_eq!(letters[0].body["check_log"], json!(file));
            assert_eq!(letters[1].body["check_log"], json!(replacement));
            assert_eq!(letters[1].body["failure"], "check-2 failed");
        } else {
            assert_eq!(t.status, Status::Queued);
            assert_eq!(d.outcome, "failed");
            assert!(e.board.letters.is_empty());
        }
    }
}

#[test]
fn t8_declining_after_three_failures_resets_only_on_a_valid_answer() {
    let mut b = board();
    let mut e = Edit::new(&mut b, 2, next);
    let id = active(&mut e);
    e.change(&id).unwrap().write_code = true;
    for n in 0..3 {
        if n > 0 {
            e.start(&id).unwrap();
        }
        deliver(&mut e, &id);
        e.failed_check(&id, "exit 41").unwrap();
    }
    let confirm = e.board.letters.values().next().unwrap();
    assert_eq!(confirm.source, "check");
    let key = confirm.id.clone();
    assert!(e.reply(&key, answer("invalid")).is_err());
    assert_eq!(e.task(&id).unwrap().check_failures, 3);

    let effects = e.reply(&key, answer("no")).unwrap();
    assert_eq!(effects.cancel, std::slice::from_ref(&id));
    assert_eq!(e.task(&id).unwrap().status, Status::Cancelling);
    assert_eq!(e.task(&id).unwrap().check_failures, 0);
    assert!(e.reply(&key, answer("yes")).is_err());
    assert_eq!(e.task(&id).unwrap().status, Status::Cancelling);
}
