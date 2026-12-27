//! Words within a line: bold, slanted, struck out, code and links.

/// Letters that look the same.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Span {
    pub text: String,
    pub look: Look,
    /// The address the words lead to, checked to be one.
    pub link: Option<String>,
    /// It stands in the place of a picture.
    pub picture: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Look {
    pub bold: bool,
    pub slanted: bool,
    pub struck: bool,
    pub code: bool,
}

impl Span {
    pub(super) fn plain(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            ..Self::default()
        }
    }
}

/// How far the end of a mark is looked for.
const REACH: usize = 4_000;
/// How deep marks may stand in each other.
const MAX_DEPTH: usize = 6;

/// The words of a line without their marks.
pub(super) fn words(spans: &[Span]) -> String {
    spans.iter().map(|span| span.text.as_str()).collect()
}

pub(super) fn spans(text: &str) -> Vec<Span> {
    let mut out = Vec::new();
    read(text, Look::default(), 0, &mut out);
    out
}

fn read(text: &str, look: Look, depth: usize, out: &mut Vec<Span>) {
    let mut plain = String::new();
    let mut at = 0;
    while let Some(letter) = text[at..].chars().next() {
        let rest = &text[at..];
        if letter == '\\'
            && let Some(next) = rest[1..].chars().next().filter(char::is_ascii_punctuation)
        {
            plain.push(next);
            at += 2;
            continue;
        }
        let word_before = text[..at].ends_with(|c: char| c.is_alphanumeric());
        let found = if depth < MAX_DEPTH {
            marked(rest, word_before)
        } else {
            None
        };
        let Some((length, found)) = found else {
            plain.push(letter);
            at += letter.len_utf8();
            continue;
        };
        at += length;
        push(out, &mut plain, look);
        match found {
            Found::Code(inside) => out.push(Span {
                text: inside.to_owned(),
                look: Look { code: true, ..look },
                ..Span::default()
            }),
            Found::Marked(change, inside) => {
                let mut inner = look;
                change(&mut inner);
                read(inside, inner, depth + 1, out);
            }
            Found::Link(inside, address) => link(inside, address, look, depth, out),
            Found::Picture(words, address) => out.push(Span {
                text: picture(words, address),
                look,
                link: None,
                picture: true,
            }),
        }
    }
    push(out, &mut plain, look);
}

/// What stands in the place of a picture, which is not put in.
fn picture(words: &str, address: &str) -> String {
    // One written into the text itself is no address.
    let address = Some(address.trim()).filter(|address| !address.starts_with("data:"));
    let told = match (words.trim(), address.unwrap_or_default()) {
        ("", "") => return "[picture]".to_owned(),
        ("", told) | (told, "") => told.to_owned(),
        (words, address) => format!("{words} ({address})"),
    };
    format!("[picture: {told}]")
}

fn push(out: &mut Vec<Span>, plain: &mut String, look: Look) {
    if !plain.is_empty() {
        out.push(Span {
            text: std::mem::take(plain),
            look,
            ..Span::default()
        });
    }
}

/// What a mark does to the look of its words.
type Change = fn(&mut Look);

enum Found<'t> {
    Code(&'t str),
    Marked(Change, &'t str),
    Link(&'t str, &'t str),
    Picture(&'t str, &'t str),
}

/// What begins here and how long it is, its marks included.
fn marked(rest: &str, word_before: bool) -> Option<(usize, Found<'_>)> {
    let near = within(rest);
    if near.starts_with('`') {
        // Code ends with as many signs as it starts with.
        let count = near.bytes().take_while(|b| *b == b'`').count();
        let (signs, inside) = near.split_at(count);
        let end = inside.find(signs).filter(|end| *end > 0)?;
        return Some((end + 2 * count, Found::Code(&inside[..end])));
    }
    let marks: [(&str, Change); 5] = [
        ("**", |look| look.bold = true),
        ("__", |look| look.bold = true),
        ("~~", |look| look.struck = true),
        ("*", |look| look.slanted = true),
        ("_", |look| look.slanted = true),
    ];
    for (mark, change) in marks {
        let Some(inside) = near.strip_prefix(mark) else {
            continue;
        };
        // `snake_case` and `2 * 3 * 4` hold no marks.
        if inside.starts_with(char::is_whitespace) || (mark.starts_with('_') && word_before) {
            return None;
        }
        let end = closing(inside, mark)?;
        return Some((end + 2 * mark.len(), Found::Marked(change, &inside[..end])));
    }
    if let Some(inside) = near.strip_prefix("![") {
        let (words, address, length) = bracketed(inside)?;
        return Some((length + 2, Found::Picture(words, address)));
    }
    if let Some(inside) = near.strip_prefix('[') {
        let (words, address, length) = bracketed(inside)?;
        return Some((length + 1, Found::Link(words, address)));
    }
    if let Some(inside) = near.strip_prefix('<') {
        let end = inside.find('>')?;
        let address = &inside[..end];
        let known = ["http://", "https://", "mailto:"];
        return known
            .iter()
            .any(|scheme| address.starts_with(scheme))
            .then(|| (end + 2, Found::Link(address, address)));
    }
    if !word_before && (near.starts_with("http://") || near.starts_with("https://")) {
        let end = near.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"'));
        let address = near[..end.unwrap_or(near.len())]
            .trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '*', '_', '\'']);
        return Some((address.len(), Found::Link(address, address)));
    }
    None
}

/// As much of the text as is looked at for the end of a mark.
fn within(rest: &str) -> &str {
    let mut end = rest.len().min(REACH);
    while !rest.is_char_boundary(end) {
        end -= 1;
    }
    &rest[..end]
}

/// Where a mark ends: before a space it does not, nor inside a word for `_`.
fn closing(inside: &str, mark: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(found) = inside[from..].find(mark) {
        let at = from + found;
        let before = inside[..at].chars().next_back();
        let after = inside[at + mark.len()..].chars().next();
        let single = mark.len() == 1;
        // A single sign that is half of a double one is not its end.
        let half = single && (after == mark.chars().next() || before == mark.chars().next());
        let in_word = mark.starts_with('_') && after.is_some_and(char::is_alphanumeric);
        let open = before.is_none_or(|c| c.is_whitespace() || c == '\\');
        if !half && !in_word && !open {
            // Of three signs in a row the first one ends a mark inside.
            let three = !single && after == mark.chars().next();
            return Some(at + usize::from(three));
        }
        from = at
            + if half {
                2.min(inside.len() - at)
            } else {
                mark.len()
            };
        if !inside.is_char_boundary(from) {
            return None;
        }
    }
    None
}

/// `words](address)`, and its length.
fn bracketed(inside: &str) -> Option<(&str, &str, usize)> {
    let middle = inside.find("](")?;
    let words = &inside[..middle];
    if words.contains('\n') {
        return None;
    }
    let address = &inside[middle + 2..];
    let mut depth = 0usize;
    let end = address.char_indices().find_map(|(at, c)| match c {
        '(' => {
            depth += 1;
            None
        }
        ')' if depth == 0 => Some(at),
        ')' => {
            depth -= 1;
            None
        }
        _ => None,
    })?;
    // A title in quotes can follow the address.
    let bare = address[..end].trim().split(" \"").next()?.trim();
    Some((words, bare, middle + 2 + end + 1))
}

fn link(inside: &str, address: &str, look: Look, depth: usize, out: &mut Vec<Span>) {
    let from = out.len();
    if inside == address {
        out.push(Span {
            text: inside.strip_prefix("mailto:").unwrap_or(inside).to_owned(),
            look,
            ..Span::default()
        });
    } else {
        read(inside, look, depth + 1, out);
    }
    if let Some(checked) = checked(address) {
        for span in &mut out[from..] {
            span.link.get_or_insert_with(|| checked.clone());
        }
    } else if inside != address && !address.starts_with('#') {
        // It stays to be read, and leads nowhere.
        out.push(Span {
            text: format!(" ({address})"),
            look,
            ..Span::default()
        });
    }
}

/// An address a document may lead to: the web and mail, never a file or a
/// program. Written as an address must be, or a program would call the
/// document damaged.
fn checked(address: &str) -> Option<String> {
    let parsed = url::Url::parse(address).ok()?;
    let known = matches!(parsed.scheme(), "http" | "https" | "mailto");
    (known && address.len() <= 2_000).then(|| parsed.to_string())
}
