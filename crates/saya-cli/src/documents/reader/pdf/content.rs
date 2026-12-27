//! What the drawing commands themselves give away. A stream without a checksum
//! still shows some damage: a command that does not exist, one that names a
//! font the page does not have, or commands that cannot be read to their end.

use hayro_interpret::hayro_syntax::content::TypedIter;
use hayro_interpret::hayro_syntax::content::ops::TypedInstruction;
use hayro_interpret::hayro_syntax::object::Stream;
use hayro_interpret::hayro_syntax::object::dict::keys;
use hayro_interpret::hayro_syntax::page::{Page, Resources};

/// A command no document knows. It is put after the last one: when it is not
/// met, the commands before it were not read to their end.
const LAST: &[u8] = b"sayalast";

/// Whether the page's own commands are spoiled.
pub(super) fn page_spoiled(page: &Page<'_>) -> bool {
    match page.page_stream() {
        Some(commands) => spoiled(commands, Some(page.resources())),
        None => page.raw().contains_key(keys::CONTENTS),
    }
}

/// Whether the commands of a form drawn by pages are spoiled.
pub(super) fn form_spoiled(form: &Stream<'_>) -> bool {
    form.decoded_data()
        .is_ok_and(|commands| spoiled(&commands, None))
}

/// `resources` are the ones the fonts are named in, where that is known.
fn spoiled(commands: &[u8], resources: Option<&Resources<'_>>) -> bool {
    let marked = [commands, b"\n", LAST, b"\n"].concat();
    let mut left = TypedIter::new(&marked);
    while let Some(command) = left.next() {
        match command {
            TypedInstruction::Fallback(name) => {
                let name: &[u8] = name.as_ref();
                return name != LAST;
            }
            TypedInstruction::TextFont(font)
                if resources.is_some_and(|resources| resources.get_font(font.0).is_none()) =>
            {
                return true;
            }
            _ => {}
        }
    }
    true
}
