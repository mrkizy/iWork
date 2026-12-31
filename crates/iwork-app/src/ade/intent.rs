//! O-7 原话中的动作判断。归属仍由总入口决定，否定某一项时还要核对工具实际要改的任务。
use iwork_core::ade::descendants;
use iwork_domain::ade::Board;

const QUOTES: [(char, char); 6] = [
    ('「', '」'),
    ('『', '』'),
    ('“', '”'),
    ('《', '》'),
    ('"', '"'),
    ('`', '`'),
];

// 用等字节数空格盖住标题里的动词和标点，后续能用同一范围取回原文。
fn outside_titles(input: &str) -> String {
    let mut close = None;
    let mut result = String::with_capacity(input.len());
    for ch in input.chars() {
        if let Some(end) = close {
            if ch == end {
                close = None;
            }
        } else if let Some((_, end)) = QUOTES.iter().find(|(start, _)| *start == ch) {
            close = Some(*end);
        } else {
            result.push(ch);
            continue;
        }
        result.extend(std::iter::repeat_n(' ', ch.len_utf8()));
    }
    result
}

fn object_text(text: &str) -> &str {
    text.trim()
        .trim_end_matches(['。', '！', '？', '!', '?', '；', ';', ',', '，', '.'])
        .trim()
}

// 自然语言描述仍由总入口匹配。明确给出的标题或编号必须唯一，不能回退为模糊描述。
enum Name<'a> {
    Described,
    Ambiguous,
    Task(&'a str),
}

fn lookup<'a>(board: &'a Board, name: &str, project: Option<&str>) -> Name<'a> {
    let mut matches = board.tasks.values().filter(|task| {
        (task.id.eq_ignore_ascii_case(name) || task.title.to_lowercase() == name)
            && project.is_none_or(|key| {
                board
                    .projects
                    .get(&task.project)
                    .is_some_and(|p| p.id.eq_ignore_ascii_case(key) || p.name.to_lowercase() == key)
            })
    });
    match (matches.next(), matches.next()) {
        (None, _) => Name::Described,
        (Some(task), None) => Name::Task(&task.id),
        _ => Name::Ambiguous,
    }
}

fn unquote(text: &str) -> Option<&str> {
    QUOTES.iter().find_map(|&(start, end)| {
        text.strip_prefix(start)?
            .strip_suffix(end)
            .filter(|s| !s.contains(end))
    })
}

fn named<'a>(board: &'a Board, text: &str) -> Name<'a> {
    let raw = object_text(text);
    if matches!(
        raw,
        "" | "它" | "它们" | "该任务" | "这个任务" | "it" | "them" | "this task"
    ) {
        return Name::Described;
    }
    let plain = raw.strip_prefix("任务").map(str::trim_start).unwrap_or(raw);
    if let Some(title) = unquote(plain) {
        return match lookup(board, title, None) {
            Name::Described => Name::Ambiguous,
            found => found,
        };
    }
    let complete = lookup(board, raw, None);
    if !matches!(complete, Name::Described) {
        return complete;
    }
    // 「的」可能也在项目名或标题中，检查引号外的切分，结果不唯一就不执行。
    let known = |s: &str| {
        board
            .projects
            .values()
            .any(|p| p.id.eq_ignore_ascii_case(s) || p.name.to_lowercase() == s)
    };
    let mut qualified = false;
    let mut selected = None;
    for (index, _) in outside_titles(raw).match_indices('的') {
        let prefix = raw[..index].trim();
        let prefix = if known(prefix) {
            prefix
        } else {
            prefix.strip_suffix("项目").unwrap_or(prefix).trim_end()
        };
        let project = unquote(prefix).unwrap_or(prefix);
        let name = raw[index + '的'.len_utf8()..].trim_start();
        let short = name
            .strip_prefix("任务")
            .map(str::trim_start)
            .unwrap_or(name);
        let title = unquote(short);
        if !known(project) {
            qualified |= title.is_some();
            continue;
        }
        qualified = true;
        let exact = lookup(board, title.unwrap_or(name), Some(project));
        let result = match exact {
            Name::Described if short != name && title.is_none() => {
                lookup(board, short, Some(project))
            }
            found => found,
        };
        match result {
            Name::Described => (),
            Name::Task(id) if selected.is_none_or(|key| key == id) => selected = Some(id),
            _ => return Name::Ambiguous,
        }
    }
    match selected {
        Some(id) => Name::Task(id),
        None if qualified => Name::Ambiguous,
        None => Name::Described,
    }
}

// 只有每个被排除对象都能唯一识别、且不会受到本次调用影响时，才允许同一条消息另有肯定指令。
fn other_tasks(board: &Board, target: &str, cancel: bool, text: &str) -> bool {
    let affected = if cancel {
        descendants(board, target)
    } else {
        vec![target.to_owned()]
    };
    if matches!(
        object_text(text),
        "其他任务"
            | "其它任务"
            | "任何其他任务"
            | "其他任何任务"
            | "any other task"
            | "any other tasks"
            | "other tasks"
    ) {
        return !affected
            .iter()
            .any(|id| id != target && board.tasks.get(id).is_some_and(|t| !t.status.ended()));
    }
    let separate = |id: &str| !affected.iter().any(|x| x == id);
    if let Name::Task(id) = named(board, text) {
        return separate(id);
    }
    text.split(['、', '和', '或', '与'])
        .flat_map(|s| s.split(" or "))
        .flat_map(|s| s.split(" and "))
        .all(|s| matches!(named(board,s),Name::Task(id) if separate(id)))
}

fn part_of_word(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

pub(super) fn requested(board: &Board, target: &str, original: &str, cancel: bool) -> bool {
    let verbs: &[&str] = if cancel {
        &["取消", "停止", "终止", "撤销", "cancel", "stop", "abort"]
    } else {
        &[
            "重试",
            "再试",
            "重跑",
            "重新运行",
            "retry",
            "rerun",
            "try again",
        ]
    };
    let original = original.to_lowercase();
    let input = outside_titles(&original);
    let mut rest = original.as_str();
    let mut has_exclusions = false;
    let mut names_target = false;
    let mut has_names = false;
    let mut found = false;
    for sentence in input.split_inclusive(['。', '！', '？', '!', '?', '\n', '；', ';']) {
        let uncertain = sentence.ends_with(['？', '?'])
            || "如果 假如 是否 能否 怎么 如何 为什么 请问 要是 能不能 什么情况 吗"
                .split_whitespace()
                .any(|word| sentence.contains(word))
            || sentence.contains("if ")
            || sentence.contains("how to ");
        for clause in sentence.split_inclusive([',', '，']) {
            let (raw, more) = rest.split_at(clause.len());
            rest = more;
            'verbs: for verb in verbs {
                for (index, _) in clause.match_indices(verb) {
                    let prefix = &clause[..index];
                    let suffix = &clause[index + verb.len()..];
                    let object = &raw[index + verb.len()..];
                    if verb.is_ascii()
                        && (prefix.ends_with(part_of_word) || suffix.starts_with(part_of_word))
                    {
                        continue;
                    }
                    if "不要 不想 不必 别 不用 禁止 不能 无需 不可 不准 不允许"
                        .split_whitespace()
                        .any(|w| prefix.contains(w))
                        || ["do not", "don't", "don’t", "never ", "not "]
                            .iter()
                            .any(|w| prefix.contains(w))
                        || prefix.trim_end().ends_with(['不', '勿', '莫'])
                    {
                        if !other_tasks(board, target, cancel, object) {
                            return false;
                        }
                        has_exclusions = true;
                        break 'verbs;
                    }
                    if uncertain
                        || prefix.ends_with(['待', '已', '被', '可'])
                        || "按钮 功能 次数 方法 步骤 原因 策略 选项 机制 状态"
                            .split_whitespace()
                            .any(|w| suffix.starts_with(w))
                    {
                        continue;
                    }
                    match named(board, object) {
                        Name::Described => found = true,
                        Name::Ambiguous => return false,
                        Name::Task(id) => {
                            has_names = true;
                            names_target |= id == target;
                            break 'verbs;
                        }
                    }
                }
            }
        }
    }
    names_target || (found && !has_names && !has_exclusions)
}
