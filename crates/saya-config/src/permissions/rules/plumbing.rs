//! Output plumbing: the pipe targets a rule's allowance does not have to name.
//!
//! A command that matches a rule and is then piped into a pure output filter
//! (`head`, `tail`, `grep`, `wc`, …) is still the command the rule names: the
//! filter only shapes what is printed. A filter earns that reading only while
//! it cannot write a file, follow a file, run a program or read one: every
//! flag is on its own allow list, a flag that takes a value is paired with it,
//! and a file operand is never accepted. A pager, `tee`, and every program not
//! listed here keep asking.

use super::filters::{FILTERS, Filter, Operands};

/// Whether `segment` is one of the pure output filters, with only the flags
/// listed for it and no file operand.
pub(crate) fn is_output_filter(segment: &str) -> bool {
    let Some(words) = shell_words(segment) else {
        return false;
    };
    let Some((program, args)) = words.split_first() else {
        return false;
    };
    let Some(filter) = FILTERS.iter().find(|filter| filter.program == program) else {
        return false;
    };
    accepts(filter, args)
}

fn accepts(filter: &Filter, args: &[String]) -> bool {
    let (mut operands, mut pattern_flag) = (0usize, false);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--" {
            operands += args.by_ref().count();
        } else if let Some(long) = arg.strip_prefix("--") {
            let (name, attached) = long
                .split_once('=')
                .map_or((long, false), |(n, _)| (n, true));
            let Some(&(_, takes)) = filter.long.iter().find(|(known, _)| *known == name) else {
                return false;
            };
            if takes && !attached && args.next().is_none() {
                return false;
            }
            pattern_flag |= name == "regexp";
        } else if arg.len() > 1 && arg.starts_with('-') {
            let cluster = &arg[1..];
            for (at, flag) in cluster.char_indices() {
                if filter.short_refused.contains(flag) {
                    return false;
                }
                if filter.short_value.contains(flag) {
                    pattern_flag |= flag == 'e';
                    let attached = at + flag.len_utf8() < cluster.len();
                    if !attached && args.next().is_none() {
                        return false;
                    }
                    break;
                }
            }
        } else {
            operands += 1;
        }
    }
    match filter.operands {
        Operands::None => operands == 0,
        Operands::Pattern => operands <= usize::from(!pattern_flag),
        Operands::Sets => operands <= 2,
    }
}

/// Splits a segment into words the way a shell reads quotes: `"a b"` is one
/// word. `None` when a quote is left open.
fn shell_words(text: &str) -> Option<Vec<String>> {
    let (mut words, mut word, mut started) = (Vec::new(), String::new(), false);
    let mut chars = text.chars();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('"'), '\\') => word.extend(chars.next()),
            (Some(_), c) => word.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                started = true;
            }
            (None, '\\') => {
                word.extend(chars.next());
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            (None, c) => {
                word.push(c);
                started = true;
            }
        }
    }
    if quote.is_some() {
        return None;
    }
    if started {
        words.push(word);
    }
    Some(words)
}
