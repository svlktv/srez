use crate::capture::Frame;

const PIXEL_LIMIT: usize = 48_000_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Append {
    Added,
    Same,
    NoOverlap,
    Limit,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ScrollStep {
    Advance,
    Resample,
    Rewind,
    Complete,
    Manual,
    Stop,
}

const WHEEL_STEP: i16 = 120;

pub struct AutoProgress {
    step: i16,
    rewinding: bool,
    added: bool,
    unchanged: u8,
    unresolved: u8,
}

impl Default for AutoProgress {
    fn default() -> Self {
        Self {
            step: WHEEL_STEP,
            rewinding: false,
            added: false,
            unchanged: 0,
            unresolved: 0,
        }
    }
}

impl AutoProgress {
    pub fn wheel_delta(&self) -> i16 {
        if self.rewinding {
            self.step
        } else {
            -self.step
        }
    }

    pub fn rewinding(&self) -> bool {
        self.rewinding
    }

    pub fn after(&mut self, result: Append) -> ScrollStep {
        if self.rewinding {
            if result == Append::Same {
                self.rewinding = false;
                self.step /= 2;
                self.unresolved = 0;
                self.unchanged = 0;
                return ScrollStep::Advance;
            }
            self.unresolved += 1;
            return if self.unresolved < 3 {
                ScrollStep::Resample
            } else {
                ScrollStep::Stop
            };
        }

        match result {
            Append::Added => {
                self.added = true;
                self.unchanged = 0;
                self.unresolved = 0;
                ScrollStep::Advance
            }
            Append::Same => {
                self.unresolved = 0;
                self.unchanged += 1;
                let attempts = (WHEEL_STEP / self.step).max(2) as u8;
                if self.unchanged < attempts {
                    ScrollStep::Advance
                } else if self.added {
                    ScrollStep::Complete
                } else {
                    ScrollStep::Manual
                }
            }
            Append::NoOverlap => {
                self.unresolved += 1;
                if self.unresolved < 3 {
                    ScrollStep::Resample
                } else if self.step > 30 {
                    self.rewinding = true;
                    self.unresolved = 0;
                    ScrollStep::Rewind
                } else {
                    ScrollStep::Stop
                }
            }
            Append::Limit => ScrollStep::Complete,
        }
    }
}

const LANES: usize = 8;
type Row = [u64; LANES];

pub struct ScrollStack {
    combined: Frame,
    previous: Vec<Row>,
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

    pub fn matches_previous(&self, frame: &Frame) -> bool {
        frame.w == self.width()
            && frame.h as usize == self.previous.len()
            && row_signatures(frame) == self.previous
    }

    pub fn push(&mut self, next: Frame) -> Append {
        if next.w != self.width() || next.h as usize != self.previous.len() {
            return Append::NoOverlap;
        }
        let rows = row_signatures(&next);
        if rows == self.previous {
            return Append::Same;
        }
        let Some((offset, seam)) = overlap(&self.previous, &rows) else {
            return Append::NoOverlap;
        };
        let height = self.height() + offset as i32;
        if height as usize * next.w as usize > PIXEL_LIMIT {
            return Append::Limit;
        }
        let stride = next.w as usize * 4;
        let keep = self.combined.h as usize - self.previous.len() + offset + seam;
        self.combined.data.truncate(keep * stride);
        self.combined
            .data
            .extend_from_slice(&next.data[seam * stride..]);
        self.combined.h = height;
        self.previous = rows;
        Append::Added
    }

    pub fn image(&self) -> &Frame {
        &self.combined
    }

    pub fn finish(self) -> Frame {
        self.combined
    }
}

fn row_signatures(frame: &Frame) -> Vec<Row> {
    let width = frame.w as usize;
    let margin = (width / 32).min(16);
    let span = width - 2 * margin;
    frame
        .data
        .chunks_exact(width * 4)
        .map(|row| {
            std::array::from_fn(|lane| {
                let start = margin + span * lane / LANES;
                let end = margin + span * (lane + 1) / LANES;
                let mut hash = 0xcbf29ce484222325_u64;
                let first = &row[start * 4..start * 4 + 3];
                let mut textured = false;
                for x in (start..end).step_by(((end - start) / 12).max(1)) {
                    let pixel = &row[x * 4..x * 4 + 3];
                    textured |= pixel != first;
                    for &channel in pixel {
                        hash = (hash ^ u64::from(channel)).wrapping_mul(0x100000001b3);
                    }
                }
                (hash << 1) | u64::from(textured)
            })
        })
        .collect()
}

fn row_matches(stationary: &Row, shifted: &Row, next: &Row) -> (usize, usize) {
    let mut eligible = 0;
    let mut matched = 0;
    for lane in 0..LANES {
        let patch = next[lane];
        if patch & 1 == 0 || stationary[lane] == patch {
            continue;
        }
        eligible += 1;
        matched += usize::from(shifted[lane] == patch);
    }
    (eligible, matched)
}

fn overlap(previous: &[Row], next: &[Row]) -> Option<(usize, usize)> {
    let height = previous.len();
    let min_overlap = (height / 5).max(24);
    let mut best = (0, 0);
    let mut second = 0;
    let stride = (height / 480).max(1);

    for offset in 1..=height.saturating_sub(min_overlap) {
        let common = height - offset;
        let mut eligible = [0; LANES];
        let mut matched = [0; LANES];
        for row in (2..common - 2).step_by(stride) {
            for lane in 0..LANES {
                let patch = next[row][lane];
                if patch & 1 != 0 && previous[row][lane] != patch {
                    eligible[lane] += 1;
                    matched[lane] += usize::from(previous[row + offset][lane] == patch);
                }
            }
        }
        let reliable = matched
            .into_iter()
            .zip(eligible)
            .filter(|&(hits, total)| hits >= 6 && hits * 100 >= total * 60);
        let (support, score) = reliable.fold((0, 0), |(support, score), (hits, total)| {
            (support + hits, score + (4 * hits - total))
        });
        if support < 10 {
            continue;
        }
        if score > best.1 {
            second = best.1;
            best = (offset, score);
        } else {
            second = second.max(score);
        }
    }

    let (offset, score) = best;
    if score == 0 || second * 100 >= score * 91 {
        return None;
    }
    let common = height - offset;
    let seam = (2..common - 2)
        .filter(|&row| row_matches(&previous[row], &previous[row + offset], &next[row]).1 != 0)
        .min_by_key(|&row| row.abs_diff(common / 2))?;
    Some((offset, seam))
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

    #[test]
    fn keeps_the_last_row_when_the_page_stops_one_pixel_lower() {
        let mut stack = ScrollStack::new(section(0));
        assert_eq!(stack.push(section(1)), Append::Added);
        assert_eq!(stack.height(), 111);
    }

    #[test]
    fn auto_copies_at_the_end_only_if_scrolling_extended_the_image() {
        let mut stalled = AutoProgress::default();
        assert_eq!(stalled.after(Append::Same), ScrollStep::Advance);
        assert_eq!(stalled.after(Append::Same), ScrollStep::Manual);

        let mut running = AutoProgress::default();
        assert_eq!(running.after(Append::Same), ScrollStep::Advance);
        assert_eq!(running.after(Append::Added), ScrollStep::Advance);
        assert_eq!(running.after(Append::Same), ScrollStep::Advance);
        assert_eq!(running.after(Append::Same), ScrollStep::Complete);
    }

    #[test]
    fn resamples_then_rewinds_and_retries_with_a_smaller_step() {
        let mut running = AutoProgress::default();
        assert_eq!(running.after(Append::NoOverlap), ScrollStep::Resample);
        assert_eq!(running.after(Append::Added), ScrollStep::Advance);
        for _ in 0..2 {
            assert_eq!(running.after(Append::NoOverlap), ScrollStep::Resample);
        }
        assert_eq!(running.after(Append::NoOverlap), ScrollStep::Rewind);
        assert_eq!(running.wheel_delta(), 120);
        assert_eq!(running.after(Append::NoOverlap), ScrollStep::Resample);
        assert_eq!(running.after(Append::Same), ScrollStep::Advance);
        assert_eq!(running.wheel_delta(), -60);
    }

    #[test]
    fn scrolls_past_fixed_chrome_and_a_changing_column_without_duplicating_the_footer() {
        fn viewport(start: u32) -> Frame {
            let mut view = Frame::new(192, 192);
            for (row, line) in view.data.chunks_exact_mut(192 * 4).enumerate() {
                for (x, pixel) in line.chunks_exact_mut(4).enumerate() {
                    let (source, ink) = match row {
                        0..=17 => (40_000 + row as u32, true),
                        173.. => (50_000 + row as u32, true),
                        _ if x >= 145 => (60_000 + start * 19 + row as u32, true),
                        _ => {
                            let y = start + (row - 18) as u32;
                            (y, y % 21 < 9 && x < 111)
                        }
                    };
                    let value = source.wrapping_mul(516739).rotate_left(x as u32 % 31);
                    let color = value.to_le_bytes();
                    pixel[..3].copy_from_slice(if ink { &color[..3] } else { &[248; 3] });
                }
            }
            view
        }

        let next = viewport(92);
        let tail = &next.data[173 * 192 * 4..];
        let mut stack = ScrollStack::new(viewport(0));
        assert_eq!(stack.push(next.clone()), Append::Added);
        assert_eq!(stack.height(), 284);
        assert!(stack.matches_previous(&next));
        let output = stack.finish();
        assert_eq!(&output.data[(output.h as usize - 19) * 192 * 4..], tail);
        assert_ne!(&output.data[173 * 192 * 4..192 * 192 * 4], tail);
    }
}
