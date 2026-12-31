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

fn named<'a>(board: &'a Board, text: &str) -> Option<&'a str> {
    let raw = object_text(text);
    if matches!(
        raw,
        "它" | "它们" | "该任务" | "这个任务" | "it" | "them" | "this task"
    ) {
        return None;
    }
    let name = QUOTES
        .iter()
        .find_map(|&(start, end)| {
            let (before, body) = raw.strip_suffix(end)?.split_once(start)?;
            (before.trim().is_empty() || before.trim_end().ends_with("任务")).then_some(body)
        })
        .unwrap_or(raw);
    if name.is_empty() {
        return None;
    }
    let mut matches = board
        .tasks
        .values()
        .filter(|t| t.id.eq_ignore_ascii_case(name) || t.title.to_lowercase() == name);
    let task = matches.next()?;
    matches.next().is_none().then_some(task.id.as_str())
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
    if let Some(id) = named(board, text) {
        return separate(id);
    }
    text.split(['、', '和', '或', '与'])
        .flat_map(|s| s.split(" or "))
        .flat_map(|s| s.split(" and "))
        .all(|s| named(board, s).is_some_and(separate))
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
                    if let Some(id) = named(board, object) {
                        if id != target {
                            continue;
                        }
                        names_target = true;
                    }
                    found = true;
                }
            }
        }
    }
    found && (!has_exclusions || names_target)
}
