//! Turns rounded rectangles into pixels. Direct2D could do it too, but it brings all of Direct3D
//! and a pool of threads with it, which is several times heavier than the rest of the program.
//!
//! Every row of pixels is crossed by a few horizontal lines. On each line pieces are just spans
//! that are joined or cut, and a span covers every pixel by an exact share of its width.

/// Lines per row of pixels.
const LINES: usize = 16;

/// A rounded rectangle, a capsule or an oval, turned around its middle.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    center: (f32, f32),
    /// Halves of the width and the height.
    half: (f32, f32),
    radius: (f32, f32),
    /// Degrees clockwise.
    turn: f32,
    cut: bool,
}

impl Piece {
    pub const fn oval(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { center: (x, y), half: (w / 2.0, h / 2.0), radius: (w / 2.0, h / 2.0), turn: 0.0, cut: false }
    }

    pub const fn block(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Self {
        let (rx, ry) = (radius.min(w / 2.0).max(0.0), radius.min(h / 2.0).max(0.0));
        Self { center: (x, y), half: (w / 2.0, h / 2.0), radius: (rx, ry), turn: 0.0, cut: false }
    }

    pub const fn turn(self, turn: f32) -> Self {
        Self { turn, ..self }
    }

    pub const fn cut(self) -> Self {
        Self { cut: true, ..self }
    }

    /// Moves the piece to `x`, `y` and makes it `k` times larger. `mirror` flips it within that width first.
    pub fn place(self, (x, y): (f32, f32), k: f32, mirror: Option<f32>) -> Self {
        let (cx, turn) = mirror.map_or((self.center.0, self.turn), |w| (w - self.center.0, -self.turn));
        let by = |(a, b): (f32, f32)| (a * k, b * k);
        Self { center: (x + cx * k, y + self.center.1 * k), half: by(self.half), radius: by(self.radius), turn, ..self }
    }
}

/// A piece as a program stores it, in hundredths: there are hundreds of them, and this way they take a third of the room.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    /// The middle, the width and the height, the radius, the turn.
    numbers: [i16; 6],
    oval: bool,
    cut: bool,
}

impl Part {
    pub const fn oval(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { oval: true, ..Self::block(x, y, w, h, 0.0) }
    }

    pub const fn block(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Self {
        let numbers = [packed(x), packed(y), packed(w), packed(h), packed(radius), 0];
        Self { numbers, oval: false, cut: false }
    }

    pub const fn turn(mut self, turn: f32) -> Self {
        self.numbers[5] = packed(turn);
        self
    }

    pub const fn cut(self) -> Self {
        Self { cut: true, ..self }
    }

    pub fn piece(self) -> Piece {
        let [x, y, w, h, radius, turn] = self.numbers.map(|n| f32::from(n) / 100.0);
        let piece = if self.oval { Piece::oval(x, y, w, h) } else { Piece::block(x, y, w, h, radius) };
        Piece { turn, cut: self.cut, ..piece }
    }
}

const fn packed(v: f32) -> i16 {
    let v = v * 100.0;
    assert!(v.abs() < i16::MAX as f32, "too large for a part");
    (if v < 0.0 { v - 0.5 } else { v + 0.5 }) as i16
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Area {
    pub const ALL: Self = Self { left: f32::MIN, top: f32::MIN, right: f32::MAX, bottom: f32::MAX };

    pub fn within(self, other: Self) -> Self {
        Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }
}

/// A piece ready to be crossed by lines.
enum Outline {
    Straight(Piece),
    /// Corners of a polygon: precise enough for any size the program draws.
    Turned(Vec<(f32, f32)>),
}

impl Outline {
    fn new(piece: Piece) -> Self {
        if piece.turn == 0.0 {
            return Self::Straight(piece);
        }
        const STEPS: usize = 16;
        let (sin, cos) = piece.turn.to_radians().sin_cos();
        let (w, h) = (piece.half.0 - piece.radius.0, piece.half.1 - piece.radius.1);
        let corners = [(w, h), (-w, h), (-w, -h), (w, -h)];
        let point = |i: usize| {
            let (corner, step) = (i / (STEPS + 1), i % (STEPS + 1));
            let angle = (corner as f32 + step as f32 / STEPS as f32) * std::f32::consts::FRAC_PI_2;
            let x = corners[corner].0 + piece.radius.0 * angle.cos();
            let y = corners[corner].1 + piece.radius.1 * angle.sin();
            (piece.center.0 + x * cos - y * sin, piece.center.1 + x * sin + y * cos)
        };
        Self::Turned((0..4 * (STEPS + 1)).map(point).collect())
    }

    fn area(&self) -> Area {
        match self {
            Self::Straight(Piece { center: (x, y), half: (w, h), .. }) => {
                Area { left: x - w, top: y - h, right: x + w, bottom: y + h }
            }
            Self::Turned(points) => points.iter().fold(NOTHING, |a, &(x, y)| Area {
                left: a.left.min(x),
                top: a.top.min(y),
                right: a.right.max(x),
                bottom: a.bottom.max(y),
            }),
        }
    }

    /// Where a horizontal line enters and leaves the piece.
    fn span(&self, y: f32) -> Option<(f32, f32)> {
        match self {
            Self::Straight(p) => {
                let away = (y - p.center.1).abs();
                if away >= p.half.1 {
                    return None;
                }
                let into = away - (p.half.1 - p.radius.1);
                let inset =
                    if into > 0.0 { p.radius.0 * (1.0 - (1.0 - (into / p.radius.1).powi(2)).sqrt()) } else { 0.0 };
                let w = p.half.0 - inset;
                Some((p.center.0 - w, p.center.0 + w))
            }
            Self::Turned(points) => {
                let (mut from, mut to) = (f32::MAX, f32::MIN);
                let mut a = points[points.len() - 1];
                for &b in points {
                    if (a.1 <= y) != (b.1 <= y) {
                        let x = a.0 + (b.0 - a.0) * (y - a.1) / (b.1 - a.1);
                        (from, to) = (from.min(x), to.max(x));
                    }
                    a = b;
                }
                (from < to).then_some((from, to))
            }
        }
    }
}

const NOTHING: Area = Area { left: f32::MAX, top: f32::MAX, right: f32::MIN, bottom: f32::MIN };

/// Pieces put together in order: each one is added or cut out of what is already there.
struct Figure {
    outlines: Vec<(Outline, bool)>,
    area: Area,
    spans: Vec<(f32, f32)>,
}

impl Figure {
    fn new(pieces: impl Iterator<Item = Piece>) -> Self {
        let outlines: Vec<_> = pieces.map(|p| (Outline::new(p), p.cut)).collect();
        let area = outlines.iter().filter(|(_, cut)| !cut).map(|(o, _)| o.area()).fold(NOTHING, |a, b| Area {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        });
        Self { outlines, area, spans: Vec::with_capacity(8) }
    }

    /// Which pieces all the lines between `from` and `to` cross, if they cross each one in the same place: between
    /// round corners every row of pixels is the same. A bit for every piece.
    fn steady(&self, from: f32, to: f32) -> Option<u64> {
        if self.outlines.len() > 64 {
            return None;
        }
        self.outlines.iter().enumerate().try_fold(0, |crossed, (i, (outline, _))| {
            let Outline::Straight(p) = outline else { return None };
            let (top, bottom) = (p.center.1 - p.half.1, p.center.1 + p.half.1);
            if to <= top || from >= bottom {
                return Some(crossed);
            }
            let flat = p.half.1 - p.radius.1;
            (from >= p.center.1 - flat && to <= p.center.1 + flat).then_some(crossed | 1 << i)
        })
    }

    /// Everything the line `y` crosses, in no particular order and without overlaps.
    fn cross(&mut self, y: f32) -> &[(f32, f32)] {
        let spans = &mut self.spans;
        spans.clear();
        for (outline, cut) in &self.outlines {
            let Some((mut from, mut to)) = outline.span(y) else { continue };
            if *cut {
                for i in (0..spans.len()).rev() {
                    let (a, b) = spans[i];
                    if b > from && a < to {
                        spans.swap_remove(i);
                        spans.extend([(a, from), (to, b)].into_iter().filter(|(a, b)| a < b));
                    }
                }
            } else {
                spans.retain(|&(a, b)| {
                    let apart = b < from || a > to;
                    if !apart {
                        (from, to) = (from.min(a), to.max(b));
                    }
                    apart
                });
                spans.push((from, to));
            }
        }
        spans
    }
}

/// Calls `paint` for every row of pixels with the number of the row, of its first pixel
/// and the covered share of each pixel from 0 to 1.
pub fn cover(pieces: impl Iterator<Item = Piece>, clip: Area, mut paint: impl FnMut(i32, i32, &[f32])) {
    let mut figure = Figure::new(pieces);
    let area = figure.area.within(clip);
    if area.left >= area.right || area.top >= area.bottom {
        return;
    }
    let first = area.left.floor();
    let width = (area.right.ceil() - first) as usize;
    let mut row = vec![0.0f32; width + 2];
    let mut before = None;
    for y in area.top.floor() as i32..area.bottom.ceil() as i32 {
        // Lines share only the part of the row inside the figure, so straight edges come out exact.
        let (from, to) = (area.top.max(y as f32), area.bottom.min(y as f32 + 1.0));
        let weight = (to - from) / LINES as f32;
        let steady = figure.steady(from, to).filter(|_| to - from == 1.0);
        if steady.is_some() && steady == before {
            paint(y, first as i32, &row[..width]);
            continue;
        }
        before = steady;
        row.fill(0.0);
        for line in 0..LINES {
            for &(a, b) in figure.cross(from + (line as f32 + 0.5) * weight) {
                let (a, b) = (a.max(area.left) - first, b.min(area.right) - first);
                if a < b {
                    // The row holds differences between neighbors, a sum over it restores the coverage.
                    for (x, w) in [(a, weight), (b, -weight)] {
                        let share = x.fract();
                        row[x as usize] += w * (1.0 - share);
                        row[x as usize + 1] += w * share;
                    }
                }
            }
        }
        let mut sum = 0.0;
        for v in &mut row {
            sum += *v;
            *v = sum.clamp(0.0, 1.0);
        }
        paint(y, first as i32, &row[..width]);
    }
}

/// What the figure really takes after everything has been cut out of it.
pub fn bounds(pieces: &[Piece]) -> Area {
    const STEP: f32 = 1.0 / 32.0;
    let mut figure = Figure::new(pieces.iter().copied());
    let (mut found, mut y) = (NOTHING, figure.area.top + STEP / 2.0);
    while y < figure.area.bottom {
        for &(a, b) in figure.cross(y) {
            found.left = found.left.min(a);
            found.right = found.right.max(b);
            found.top = found.top.min(y - STEP / 2.0);
            found.bottom = y + STEP / 2.0;
        }
        y += STEP;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_loses_nothing() {
        let same = |part: Part, piece: Piece| assert_eq!(format!("{:?}", part.piece()), format!("{piece:?}"));
        same(Part::oval(8.35, 7.8, 15.2, 15.6).turn(-28.33), Piece::oval(8.35, 7.8, 15.2, 15.6).turn(-28.33));
        same(Part::block(9.0, -5.0, 40.0, 30.0, 0.0).cut(), Piece::block(9.0, -5.0, 40.0, 30.0, 0.0).cut());
        same(Part::block(0.93, 8.11, 0.85, 5.0, 0.42), Piece::block(0.93, 8.11, 0.85, 5.0, 0.42));
    }

    fn sum(pieces: &[Piece], clip: Area) -> f32 {
        let mut sum = 0.0;
        cover(pieces.iter().copied(), clip, |_, _, row| sum += row.iter().sum::<f32>());
        sum
    }

    #[test]
    fn covers_as_much_as_geometry_says() {
        let pi = std::f32::consts::PI;
        let near = |a: f32, b: f32| assert!((a - b).abs() < b * 0.003, "{a} instead of {b}");
        let circle = Piece::oval(20.3, 20.7, 30.0, 30.0);
        near(sum(&[circle], Area::ALL), pi * 225.0);
        near(sum(&[circle.turn(30.0)], Area::ALL), pi * 225.0);
        near(sum(&[circle], Area { right: 20.3, ..Area::ALL }), pi * 225.0 / 2.0);
        near(sum(&[Piece::block(10.0, 10.0, 12.0, 8.0, 2.0)], Area::ALL), 96.0 - (4.0 - pi) * 4.0);
        near(sum(&[Piece::block(20.0, 20.0, 12.0, 8.0, 0.0).turn(37.0)], Area::ALL), 96.0);
        // A ring, and two halves that touch each other without a seam.
        near(sum(&[circle, Piece::oval(20.3, 20.7, 20.0, 20.0).cut()], Area::ALL), pi * 125.0);
        near(sum(&[Piece::block(5.25, 5.0, 4.5, 4.0, 0.0), Piece::block(9.5, 5.0, 4.0, 4.0, 0.0)], Area::ALL), 34.0);
        assert_eq!(sum(&[circle], Area { right: 1.0, ..Area::ALL }), 0.0);
        assert_eq!(sum(&[circle.cut()], Area::ALL), 0.0);
    }

    #[test]
    fn straight_edges_are_exact() {
        let mut rows = Vec::new();
        cover([Piece::block(2.0, 1.25, 2.5, 1.5, 0.0)].into_iter(), Area::ALL, |y, x, row| {
            rows.push((y, x, row.to_vec()));
        });
        let share = |s: f32| vec![0.25 * s, s, s, 0.25 * s];
        assert_eq!(rows, [(0, 0, share(0.5)), (1, 0, share(1.0))]);
    }

    #[test]
    fn repeated_rows_are_the_same_as_counted_ones() {
        // Clipped to one row there is nothing to repeat.
        let rows = |pieces: &[Piece], clip: Area| {
            let mut rows = Vec::new();
            cover(pieces.iter().copied(), clip, |y, x, row| rows.push((y, x, row.to_vec())));
            rows
        };
        let hole = Piece::block(12.0, 12.0, 6.0, 5.0, 0.0).cut();
        let round = Piece::block(9.0, 30.0, 9.3, 9.0, 3.0);
        for pieces in [
            &[Piece::block(10.3, 20.0, 17.0, 40.0, 5.0)][..],
            &[Piece::block(10.0, 20.4, 17.5, 39.0, 0.0), hole],
            &[Piece::block(10.0, 20.0, 18.0, 40.0, 8.0), hole, round.cut()],
            &[Piece::block(10.0, 10.0, 18.0, 20.0, 0.0), Piece::block(14.0, 30.0, 18.0, 20.0, 0.0)],
            &[Piece::block(10.0, 20.0, 18.0, 40.0, 0.0), round.turn(20.0).cut()],
        ] {
            let whole = rows(pieces, Area::ALL);
            let alone = |y: i32| rows(pieces, Area { top: y as f32, bottom: y as f32 + 1.0, ..Area::ALL });
            assert_eq!(whole, whole.iter().flat_map(|(y, ..)| alone(*y)).collect::<Vec<_>>());
        }
    }

    #[test]
    fn mirrors_and_measures() {
        let leaning = Piece::block(3.0, 5.0, 2.0, 8.0, 1.0).turn(20.0);
        let (a, b) = (bounds(&[leaning]), bounds(&[leaning.place((0.0, 0.0), 1.0, Some(10.0))]));
        assert!((a.left - (10.0 - b.right)).abs() < 0.05 && (a.top - b.top).abs() < 0.05, "{a:?} {b:?}");
        let cut = bounds(&[Piece::block(5.0, 5.0, 10.0, 10.0, 0.0), Piece::block(5.0, 9.0, 20.0, 4.0, 0.0).cut()]);
        assert!((cut.bottom - 7.0).abs() < 0.05 && cut.top == 0.0, "{cut:?}");
    }
}
