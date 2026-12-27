//! Lines into blocks, and the blocks into reading order.

use super::lines::Line;

/// More blocks than this are left in the order they were drawn.
const MOST_ORDERED: usize = 1_500;

/// Lines drawn one under the other.
struct Block {
    top: f32,
    low: f32,
    x0: f32,
    x1: f32,
    lines: Vec<Line>,
}

impl Block {
    fn new(line: Line) -> Self {
        Self {
            top: line.y + 0.5 * line.size,
            low: line.y,
            x0: line.x0,
            x1: line.x1,
            lines: vec![line],
        }
    }

    /// Whether the line goes on under this block.
    fn takes(&self, line: &Line) -> bool {
        let size = self.lines.last().map_or(line.size, |last| last.size);
        line.y < self.low + 0.3 * line.size
            && self.low - line.y < 4.0 * line.size.max(size)
            && line.x0 < self.x1
            && line.x1 > self.x0
    }

    fn push(&mut self, line: Line) {
        self.low = line.y;
        self.x0 = self.x0.min(line.x0);
        self.x1 = self.x1.max(line.x1);
        self.lines.push(line);
    }

    /// Stands wholly above the other and shares some of its width.
    fn above(&self, other: &Self) -> bool {
        self.low >= other.top && self.x0 < other.x1 && self.x1 > other.x0
    }
}

/// A block that stands above another is read before it. For the rest the order
/// of drawing holds, which is how columns, cells and boxes come out whole.
pub(super) fn ordered(lines: Vec<Line>) -> Vec<Line> {
    let mut blocks: Vec<Block> = Vec::new();
    for line in lines {
        match blocks.last_mut() {
            Some(block) if block.takes(&line) => block.push(line),
            _ => blocks.push(Block::new(line)),
        }
    }
    let order = if blocks.len() > MOST_ORDERED {
        (0..blocks.len()).collect()
    } else {
        reading_order(&blocks)
    };
    let mut blocks: Vec<Option<Block>> = blocks.into_iter().map(Some).collect();
    order
        .into_iter()
        .filter_map(|at| blocks[at].take())
        .flat_map(|block| block.lines)
        .collect()
}

fn reading_order(blocks: &[Block]) -> Vec<usize> {
    let mut waits_for: Vec<usize> = blocks
        .iter()
        .map(|block| blocks.iter().filter(|other| other.above(block)).count())
        .collect();
    let mut taken = vec![false; blocks.len()];
    let mut order = Vec::with_capacity(blocks.len());
    while order.len() < blocks.len() {
        // A block without height could stand above itself: then the first one
        // left is taken, so that none is dropped.
        let free = (0..blocks.len())
            .find(|&at| !taken[at] && waits_for[at] == 0)
            .or_else(|| taken.iter().position(|taken| !taken));
        let Some(next) = free else { break };
        taken[next] = true;
        order.push(next);
        for at in 0..blocks.len() {
            if !taken[at] && blocks[next].above(&blocks[at]) {
                waits_for[at] = waits_for[at].saturating_sub(1);
            }
        }
    }
    order
}
