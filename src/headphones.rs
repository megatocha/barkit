//! Pictures of headphones: `models` finds the model by its name, `looks` has the shapes, and here they are drawn,
//! filled up to their charge.

pub mod looks;
pub mod models;

use crate::gfx::{Canvas, Color, Rect};
use crate::raster::Piece;
use looks::{Figure, Look};
use models::Form;

pub const HEIGHT: f32 = 18.0;
/// Pixels per unit: with fewer of them small details turn into dirt.
const ROOMY: f32 = 1.6;

/// What to fill with: the level from 0 to 1, the color of the charge and the color of the empty part.
#[derive(Clone, Copy)]
pub struct Fill {
    pub level: f32,
    pub color: Color,
    pub empty: Color,
}

/// Everything the silhouette is made of.
pub fn pieces(figure: &Figure, small: bool) -> Vec<Piece> {
    let halves = figure.shape.iter().chain(if small { figure.coarse } else { figure.fine });
    let mut all = Vec::with_capacity(32);
    for piece in halves {
        let piece = piece.piece();
        all.push(piece);
        if figure.twin {
            all.push(piece.place((0.0, 0.0), 1.0, Some(figure.width)));
        }
    }
    all.extend(figure.single.iter().map(|p| p.piece()));
    all
}

/// First the silhouette in the color of the empty part, then the same up to the charge level in its own color.
fn draw(c: &mut Canvas, figure: &'static Figure, at: (f32, f32), k: f32, mirror: bool, f: Fill) {
    let mut pieces = pieces(figure, k * c.scale < ROOMY);
    let mirror = mirror.then_some(figure.width);
    c.shape(&pieces, at, k, mirror, f.empty);
    if f.level > 0.0 {
        // The shape alone tells where the top and the bottom are: details don't change them.
        let mut area = c.gfx().bounds(figure.shape);
        if !figure.single.is_empty() {
            area.bottom = area.bottom.max(c.gfx().bounds(figure.single).bottom);
        }
        // Less than two pixels can't be seen on a rounded bottom.
        let filled = ((area.bottom - area.top) * k * f.level).max(2.5);
        let clip = Rect::new(at.0 - 2.0, at.1 + area.bottom * k - filled, figure.width * k + 4.0, filled + 1.0);
        pieces.extend(figure.pale.iter().map(|p| p.piece()));
        c.clipped(clip, |c| c.shape(&pieces, at, k, mirror, f.color));
    }
}

/// Width of one earbud or of whole over-ear headphones.
pub fn width(look: &Look) -> f32 {
    look.figure.width
}

/// One earbud of a pair.
pub fn bud(c: &mut Canvas, look: &'static Look, right: bool, at: (f32, f32), k: f32, f: Fill) {
    draw(c, &look.figure, at, k, right, f);
}

/// A pair side by side or whole over-ear headphones.
pub fn whole(c: &mut Canvas, look: &'static Look, at: (f32, f32), k: f32, fills: [Fill; 2]) {
    bud(c, look, false, at, k, fills[0]);
    if look.form != Form::OverEar {
        bud(c, look, true, (at.0 + (width(look) + gap(look)) * k, at.1), k, fills[1]);
    }
}

/// Stems stand side by side and need more air than round earbuds.
fn gap(look: &Look) -> f32 {
    if look.form == Form::Bean { 1.2 } else { 2.4 }
}

pub fn whole_width(look: &Look) -> f32 {
    if look.form == Form::OverEar { width(look) } else { 2.0 * width(look) + gap(look) }
}

/// The case, centered in its cell.
pub fn case(c: &mut Canvas, look: &'static Look, center: f32, y: f32, k: f32, f: Fill) {
    draw(c, look.case, (center - look.case.width * k / 2.0, y), k, false, f);
}
