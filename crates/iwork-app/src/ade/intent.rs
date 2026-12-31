//! O-7 只校验触发消息里是否有明确的调度动作。归属仍由总入口判断。
fn outside_titles(input: &str) -> String {
    let mut close = None;
    input
        .chars()
        .map(|ch| {
            if let Some(end) = close {
                if end == ch {
                    close = None;
                }
                return ' ';
            }
            close = match ch {
                '「' => Some('」'),
                '“' => Some('”'),
                '《' => Some('》'),
                '"' | '`' => Some(ch),
                _ => return ch,
            };
            ' '
        })
        .collect()
}

fn part_of_word(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

pub(super) fn requested(original: &str, cancel: bool) -> bool {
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
    let input = outside_titles(&original.to_lowercase());
    let mut found = false;
    for sentence in input.split_inclusive(['。', '！', '？', '!', '?', '\n', '；', ';']) {
        let uncertain = sentence.ends_with(['？', '?'])
            || "如果 假如 是否 能否 怎么 如何 为什么 请问 要是 能不能 什么情况 吗"
                .split_whitespace()
                .any(|word| sentence.contains(word))
            || sentence.contains("if ")
            || sentence.contains("how to ");
        for clause in sentence.split([',', '，']) {
            for verb in verbs {
                for (index, _) in clause.match_indices(verb) {
                    let prefix = &clause[..index];
                    let suffix = &clause[index + verb.len()..];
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
                        return false;
                    }
                    if uncertain
                        || prefix.ends_with(['待', '已', '被', '可'])
                        || "按钮 功能 次数 方法 步骤 原因 策略 选项 机制 状态"
                            .split_whitespace()
                            .any(|w| suffix.starts_with(w))
                    {
                        continue;
                    }
                    found = true;
                }
            }
        }
    }
    found
}
