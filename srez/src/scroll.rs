use crate::capture::Frame;

const PIXEL_LIMIT: usize = 48_000_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Append {
    Added,
    Same,
    NoOverlap,
    Limit,
}

pub struct ScrollStack {
    combined: Frame,
    previous: Vec<u64>,
}

impl ScrollStack {
    pub fn new(first: Frame) -> Self {
        Self {
            previous: row_signatures(&first),
            combined: first,
        }
    }

    pub fn width(&self) -> i32 {
        self.combined.w
    }
    pub fn height(&self) -> i32 {
        self.combined.h
    }

    pub fn push(&mut self, next: Frame) -> Append {
        if next.w != self.width() || next.h as usize != self.previous.len() {
            return Append::NoOverlap;
        }
        let rows = row_signatures(&next);
        if rows == self.previous {
            return Append::Same;
        }
        let Some(offset) = overlap(&self.previous, &rows) else {
            return Append::NoOverlap;
        };
        let height = self.height() + offset as i32;
        if height as usize * next.w as usize > PIXEL_LIMIT {
            return Append::Limit;
        }
        self.combined
            .data
            .extend_from_slice(&next.data[(next.h as usize - offset) * next.w as usize * 4..]);
        self.combined.h = height;
        self.previous = rows;
        Append::Added
    }

    pub fn finish(self) -> Frame {
        self.combined
    }
}

fn row_signatures(frame: &Frame) -> Vec<u64> {
    let width = frame.w as usize;
    let stride = (width / 64).max(1);
    let margin = (width / 25).min(24);
    frame
        .data
        .chunks_exact(width * 4)
        .map(|row| {
            let mut hash = 0xcbf29ce484222325_u64;
            for x in (margin..width - margin).step_by(stride) {
                for &channel in &row[x * 4..x * 4 + 3] {
                    hash = (hash ^ u64::from(channel)).wrapping_mul(0x100000001b3);
                }
            }
            hash
        })
        .collect()
}

fn overlap(previous: &[u64], next: &[u64]) -> Option<usize> {
    let height = previous.len();
    let min_overlap = (height / 5).max(28);
    let mut best: Option<(usize, usize)> = None;
    let mut runner_up = 0;
    for offset in 2..height.saturating_sub(min_overlap) + 1 {
        let common = height - offset;
        let edge = (common / 15).min(10);
        let stride = (common / 96).max(1);
        let mut eligible = 0;
        let mut matches = 0;
        for row in (edge..common - edge).step_by(stride) {
            if previous[row] == next[row] {
                continue;
            }
            eligible += 1;
            matches += usize::from(previous[row + offset] == next[row]);
        }
        if eligible < 16 || matches * 100 < eligible * 82 {
            continue;
        }
        let score = matches * 1000 / eligible;
        match best {
            Some((_, best_score)) if score <= best_score => runner_up = runner_up.max(score),
            Some((_, best_score)) => {
                runner_up = runner_up.max(best_score);
                best = Some((offset, score));
            }
            None => best = Some((offset, score)),
        }
    }
    let (offset, score) = best?;
    (score > runner_up + 35).then_some(offset)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn section(start: u32) -> Frame {
        let mut frame = Frame::new(72, 110);
        for (row, line) in frame.data.chunks_exact_mut(72 * 4).enumerate() {
            for (x, pixel) in line.chunks_exact_mut(4).enumerate() {
                let v = (start + row as u32)
                    .wrapping_mul(516739)
                    .rotate_left(x as u32 % 31);
                pixel[..3].copy_from_slice(&v.to_le_bytes()[..3]);
            }
        }
        frame
    }

    #[test]
    fn joins_the_new_rows_only() {
        let first = section(0);
        let next = section(42);
        let mut stack = ScrollStack::new(first.clone());
        assert_eq!(stack.push(first), Append::Same);
        assert_eq!(stack.push(next.clone()), Append::Added);
        assert_eq!(stack.push(section(503)), Append::NoOverlap);
        let stitched = stack.finish();
        assert_eq!(stitched.h, 152);
        assert_eq!(&stitched.data[110 * 72 * 4..], &next.data[68 * 72 * 4..]);
    }
}
