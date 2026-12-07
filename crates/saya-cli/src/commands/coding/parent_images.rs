//! The images a message carries, held from the surface that composed it to the
//! turn that sends it.
//!
//! The chat session, its queue and its port carry a message as text. The
//! images ride beside it: the surface stages them under the exact text of the
//! message ([`StagedImages::stage`]) and the turn that runs that text takes
//! them ([`StagedImages::take`]). The hold is bounded; a message that never
//! runs (replaced in the queue) leaves an entry that the next staging evicts.

use saya_agent::ImageBlock;
use std::sync::{Mutex, PoisonError};

/// The most staged messages held at once: the one running and the one queued,
/// with room for a replaced one.
const MAX_STAGED: usize = 4;

#[derive(Default)]
pub(crate) struct StagedImages {
    held: Mutex<Vec<(String, Vec<ImageBlock>)>>,
}

impl StagedImages {
    /// Holds `images` for the turn that runs `prompt`. No images, no entry.
    pub(crate) fn stage(&self, prompt: &str, images: Vec<ImageBlock>) {
        if images.is_empty() {
            return;
        }
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if held.len() == MAX_STAGED {
            held.remove(0);
        }
        held.push((prompt.to_owned(), images));
    }

    /// The images staged for `prompt`, once; empty for a message with none.
    pub(crate) fn take(&self, prompt: &str) -> Vec<ImageBlock> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        match held.iter().position(|(text, _)| text == prompt) {
            Some(at) => held.remove(at).1,
            None => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::StagedImages;
    use saya_agent::ImageBlock;

    fn image(data: &str) -> ImageBlock {
        ImageBlock {
            media_type: "image/png".into(),
            data_base64: data.into(),
        }
    }

    #[test]
    fn images_are_taken_once_by_their_own_text() {
        let staged = StagedImages::default();
        staged.stage("look", vec![image("A")]);
        assert!(staged.take("other").is_empty());
        assert_eq!(staged.take("look"), vec![image("A")]);
        assert!(staged.take("look").is_empty(), "taken once");
    }

    #[test]
    fn the_hold_is_bounded() {
        let staged = StagedImages::default();
        for n in 0..10 {
            staged.stage(&format!("m{n}"), vec![image("A")]);
        }
        assert!(staged.take("m0").is_empty(), "the oldest was evicted");
        assert_eq!(staged.take("m9").len(), 1);
    }
}
