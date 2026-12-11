//! Tables written once with a gated middle: parts laid end to end at compile
//! time, so a build without a feature states its own parts and shares the rest.

/// The parts laid end to end: how a table with a gated middle is written once.
pub(crate) const fn join<T: Copy, const N: usize>(parts: &[&[T]]) -> [T; N] {
    let mut out = [parts[0][0]; N];
    let (mut at, mut part) = (0, 0);
    while part < parts.len() {
        let mut item = 0;
        while item < parts[part].len() {
            out[at] = parts[part][item];
            at += 1;
            item += 1;
        }
        part += 1;
    }
    out
}
