//! Indic signs that are drawn in one place and written in another.

use super::Glyph;
use super::script::mark;
use super::write::Cluster;

/// R and the sign that drops its vowel: drawn as a hook.
const HOOK: &str = "\u{930}\u{94d}";
/// How far back the hook's syllable may start.
const SYLLABLE: usize = 4;

fn consonant(c: char) -> bool {
    matches!(c, '\u{915}'..='\u{939}' | '\u{958}'..='\u{95f}')
}

/// The hook of R is drawn over the end of the syllable it is spoken before.
/// Puts it there, and says whether the glyph was one.
pub(super) fn hook_before(clusters: &mut [Cluster], glyph: &Glyph) -> bool {
    let sign = |c: char| mark(c) || matches!(c, '\u{93e}'..='\u{94c}');
    let Some((before, after)) = glyph.text.split_once(HOOK) else {
        return false;
    };
    if !before.chars().chain(after.chars()).all(sign) {
        return false;
    }
    let count = clusters.len();
    let Some(mut at) = clusters
        .iter()
        .rposition(|cluster| cluster.text.chars().any(consonant))
        .filter(|&at| {
            count - at <= SYLLABLE && glyph.x < clusters[count - 1].end + 0.1 * glyph.size
        })
    else {
        return false;
    };
    while at > 0 && clusters[at - 1].text.ends_with('\u{94d}') {
        at -= 1;
    }
    clusters[at].text.insert_str(0, HOOK);
    let last = &mut clusters[count - 1];
    last.text.push_str(before);
    last.text.push_str(after);
    last.end = last.end.max(glyph.end);
    true
}

/// Vowel signs drawn before their consonant are written after it.
pub(super) fn vowels_after(text: &mut [Cluster]) {
    let drawn_before = |text: &str| {
        matches!(
            text,
            "\u{93f}"
                | "\u{9bf}"
                | "\u{9c7}"
                | "\u{9c8}"
                | "\u{a3f}"
                | "\u{abf}"
                | "\u{bc6}"
                | "\u{bc7}"
                | "\u{bc8}"
                | "\u{d46}"
                | "\u{d47}"
                | "\u{d48}"
        )
    };
    let drops_vowel = |text: &str| text.ends_with(['\u{94d}', '\u{9cd}', '\u{a4d}', '\u{acd}']);
    let mut at = 0;
    while at + 1 < text.len() {
        if drawn_before(&text[at].text) {
            let mut to = at + 1;
            while to + 1 < text.len() && drops_vowel(&text[to].text) {
                to += 1;
            }
            text[at..=to].rotate_left(1);
            at = to;
        }
        at += 1;
    }
}
