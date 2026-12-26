//! Where the library draws: nothing is painted, each glyph is noted with the
//! place it stands and the letter it says it is.

use hayro_interpret::font::{Glyph as Drawn, GlyphRun};
use hayro_interpret::hayro_cmap::{BfString, WritingMode};
use hayro_interpret::hayro_syntax::object::Dict;
use hayro_interpret::hayro_syntax::object::String as Marked;
use hayro_interpret::hayro_syntax::object::dict::keys;
use hayro_interpret::kurbo::{Affine, BezPath, Point};
use hayro_interpret::{
    BlendMode, ClipPath, Device, DrawMode, DrawProps, Image, ImageDrawProps, SoftMask,
};

use super::fonts::Mute;
use super::words::{readable, text_string};
use crate::documents::limits::MAX_GLYPHS;
use crate::documents::reader::layout::Glyph;

/// What stands for a letter nobody could name.
const UNKNOWN: &str = "\u{fffd}";

/// One page as it is drawn.
pub(super) struct Page<'m> {
    mute: &'m mut Mute,
    pub glyphs: Vec<Glyph>,
    /// Letters drawn, and those of them nobody could name.
    pub shown: usize,
    pub lost: usize,
    pub pictures: usize,
    /// Drawing what lies over the page, and not the page.
    pub over: bool,
    /// More glyphs than are kept: the document is refused.
    pub flooded: bool,
    /// For each open mark, what the writer says its glyphs read as. The first
    /// glyph takes the text and leaves the mark empty.
    marks: Vec<Option<Option<String>>>,
}

impl<'m> Page<'m> {
    pub(super) fn new(mute: &'m mut Mute) -> Self {
        Self {
            mute,
            glyphs: Vec::new(),
            shown: 0,
            lost: 0,
            pictures: 0,
            over: false,
            flooded: false,
            marks: Vec::new(),
        }
    }

    pub(super) fn lies_over(&mut self) {
        self.over = true;
        self.marks.clear();
    }

    fn glyph(&mut self, drawn: &Drawn<'_>, place: Placed) {
        if let Some(said) = self.marks.iter_mut().rev().find_map(Option::as_mut) {
            match said.take().filter(|said| !said.is_empty()) {
                Some(said) => self.letter(Some(said), place),
                None => self.widen(place),
            }
            return;
        }
        let text = drawn.as_unicode().map(|letter| match letter {
            BfString::Char(c) => c.to_string(),
            BfString::String(s) => s,
        });
        let text = text.filter(|_| !self.mute.drew(drawn));
        self.letter(text, place);
    }

    fn letter(&mut self, text: Option<String>, place: Placed) {
        self.shown += 1;
        let text = text.as_deref().and_then(readable).unwrap_or_else(|| {
            self.lost += 1;
            UNKNOWN.to_owned()
        });
        if self.glyphs.len() >= MAX_GLYPHS {
            self.flooded = true;
        } else if let Some(glyph) = place.glyph(self.over, text) {
            self.glyphs.push(glyph);
        }
    }

    /// A glyph whose text an earlier one carries takes up its room only.
    fn widen(&mut self, place: Placed) {
        let (Some(glyph), Some(last)) = (place.glyph(false, String::new()), self.glyphs.last_mut())
        else {
            return;
        };
        if glyph.angle == last.angle && (glyph.y - last.y).abs() < last.size {
            last.end = last.end.max(glyph.end);
            last.x = last.x.min(glyph.x);
        }
    }
}

/// Where one glyph is put: its transform, how far it advances and whether the
/// line runs down the page.
struct Placed {
    transform: Affine,
    advance: Option<f32>,
    down: bool,
}

impl Placed {
    fn glyph(&self, over: bool, text: String) -> Option<Glyph> {
        let origin = self.transform * Point::ZERO;
        let along = self.transform * Point::new(1000.0, 0.0) - origin;
        let up = self.transform * Point::new(0.0, 1000.0) - origin;
        let (width, size) = (along.hypot(), up.hypot());
        let measures = [width, size, origin.x, origin.y];
        if !(width > 0.0 && size > 0.0 && measures.iter().all(|value| value.is_finite())) {
            return None;
        }
        let (cos, sin, length) = if self.down {
            (-up.x / size, -up.y / size, size)
        } else {
            let advance = f64::from(self.advance.unwrap_or(500.0)) / 1000.0;
            (along.x / width, along.y / width, advance * width)
        };
        let x = origin.x * cos + origin.y * sin;
        Some(Glyph {
            x: x as f32,
            y: (origin.y * cos - origin.x * sin) as f32,
            end: (x + length) as f32,
            size: size as f32,
            angle: (sin.atan2(cos).to_degrees() / 5.0).round() as i32 % 72,
            over,
            text,
        })
    }
}

impl<'a> Device<'a> for Page<'_> {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}

    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {
        self.pictures += 1;
    }

    fn begin_marked_content(&mut self, _: &[u8], properties: Option<&Dict<'_>>) {
        let said = properties
            .and_then(|properties| properties.get::<Marked<'_>>(keys::ACTUAL_TEXT))
            .map(|said| text_string(said.as_bytes()));
        self.marks.push(said.map(Some));
    }

    fn end_marked_content(&mut self) {
        self.marks.pop();
    }

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        let down = matches!(run.writing_mode(), WritingMode::Vertical);
        for glyph in run.glyphs() {
            if self.flooded {
                return;
            }
            let advance = match &**glyph {
                Drawn::Outline(outline) => outline.advance_width(),
                Drawn::Type3(drawn) => drawn.advance_width(),
            };
            let place = Placed {
                transform: props.transform * glyph.transform(),
                advance,
                down,
            };
            self.glyph(glyph, place);
        }
    }
}
