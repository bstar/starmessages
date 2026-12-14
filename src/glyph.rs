//! Curved shapes the rounded-rectangle painter cannot draw: the bubble
//! tails and the line icons of the design. Each is rasterised here as a
//! white alpha mask at the exact physical size and sent as a CORE skin,
//! which the frontend tints to the colour asked for.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use starcore::image::{Rgba, RgbaImage};

use crate::app::Skin;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Glyph {
    /// The horn on the last bubble of a run, facing right (mine) or left.
    Tail { mine: bool },
    Search,
    Compose,
    Plus,
    Smiley,
    Heart,
    /// A filled circle: the renderer rounds large corners into a squircle.
    Disc,
}

impl Glyph {
    /// The size it is drawn at in logical pixels, and the view box its
    /// outline is given in.
    pub fn view(self) -> (f32, f32) {
        match self {
            Glyph::Tail { .. } => (20.0, 20.0),
            _ => (24.0, 24.0),
        }
    }
}

type Cache = Mutex<HashMap<(Glyph, u16, u16), Option<&'static Skin>>>;

/// The mask for `glyph` at `w`×`h` physical pixels, encoded once and kept.
pub fn skin(glyph: Glyph, w: u16, h: u16) -> Option<&'static Skin> {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let mut cache = CACHE.get_or_init(Default::default).lock().ok()?;
    *cache.entry((glyph, w, h)).or_insert_with(|| {
        let img = render(glyph, w, h);
        let (asset, png) = starcore::terminal_graphics::assets::encode_skin(&img).ok()?;
        Some(Box::leak(Box::new(Skin { asset, png, size: [w, h] })))
    })
}

/// Coverage of each pixel, sampled 4×4 for the tail's boolean outline and
/// from the distance to the outline for the stroked icons.
fn render(glyph: Glyph, w: u16, h: u16) -> RgbaImage {
    let (vw, vh) = glyph.view();
    let (sx, sy) = (vw / f32::from(w), vh / f32::from(h));
    let mut img = RgbaImage::new(u32::from(w), u32::from(h));
    for (px, py, out) in img.enumerate_pixels_mut() {
        let a = match glyph {
            Glyph::Tail { mine } => {
                let mut n = 0;
                for j in 0..4 {
                    for i in 0..4 {
                        let u = (px as f32 + (i as f32 + 0.5) / 4.0) * sx;
                        let v = (py as f32 + (j as f32 + 0.5) / 4.0) * sy;
                        let u = if mine { u } else { vw - u };
                        n += u8::from(in_tail(u, v));
                    }
                }
                f32::from(n) / 16.0
            }
            _ => {
                let p = ((px as f32 + 0.5) * sx, (py as f32 + 0.5) * sy);
                // Distance in view units to pixels: the view is square.
                let d = distance(glyph, p) / sx;
                (0.5 - d).clamp(0.0, 1.0)
            }
        };
        *out = Rgba([255, 255, 255, (a * 255.0).round() as u8]);
    }
    img
}

/// Messages' tail, as the design drew it: a 20×20 block hanging 7 past the
/// bubble's edge with its inner bottom corner rounded 16×14, less a 10-wide
/// block rounded 10 at its bottom left that carves the outside of the horn.
/// The bubble's edge is at u = 13.
fn in_tail(u: f32, v: f32) -> bool {
    let a = if u < 16.0 && v > 6.0 { ((u - 16.0) / 16.0).powi(2) + ((v - 6.0) / 14.0).powi(2) <= 1.0 } else { true };
    let b = u >= 13.0 && (!(u < 23.0 && v > 10.0) || (u - 23.0).powi(2) + (v - 10.0).powi(2) <= 100.0);
    a && !b
}

type P = (f32, f32);

fn len(a: P) -> f32 {
    (a.0 * a.0 + a.1 * a.1).sqrt()
}
fn seg(p: P, a: P, b: P) -> f32 {
    let (ab, ap) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
    let t = ((ap.0 * ab.0 + ap.1 * ab.1) / (ab.0 * ab.0 + ab.1 * ab.1)).clamp(0.0, 1.0);
    len((ap.0 - ab.0 * t, ap.1 - ab.1 * t))
}
fn poly(p: P, pts: &[P], closed: bool) -> f32 {
    let n = pts.len();
    let edges = if closed { n } else { n - 1 };
    (0..edges).map(|i| seg(p, pts[i], pts[(i + 1) % n])).fold(f32::MAX, f32::min)
}
fn ring(p: P, c: P, r: f32) -> f32 {
    (len((p.0 - c.0, p.1 - c.1)) - r).abs()
}
fn disc(p: P, c: P, r: f32) -> f32 {
    len((p.0 - c.0, p.1 - c.1)) - r
}
/// An arc of radius r about c from angle a0 to a1 (degrees, y down,
/// increasing clockwise on screen).
fn arc(p: P, c: P, r: f32, a0: f32, a1: f32) -> f32 {
    let mut t = (p.1 - c.1).atan2(p.0 - c.0).to_degrees();
    while t < a0 {
        t += 360.0;
    }
    if t <= a1 {
        return ring(p, c, r);
    }
    let end = |a: f32| (c.0 + r * a.to_radians().cos(), c.1 + r * a.to_radians().sin());
    len((p.0 - end(a0).0, p.1 - end(a0).1)).min(len((p.0 - end(a1).0, p.1 - end(a1).1)))
}
/// Signed distance to a convex polygon given clockwise on screen.
fn convex(p: P, pts: &[P]) -> f32 {
    let inside = (0..pts.len()).all(|i| {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0) >= 0.0
    });
    let d = poly(p, pts, true);
    if inside { -d } else { d }
}

/// Distance from p to the glyph's ink, in view units (negative inside).
fn distance(glyph: Glyph, p: P) -> f32 {
    match glyph {
        Glyph::Tail { .. } => 0.0,
        Glyph::Search => ring(p, (11.0, 11.0), 7.0).min(seg(p, (16.0, 16.0), (20.0, 20.0))) - 1.1,
        Glyph::Compose => {
            let frame = [
                seg(p, (12.0, 4.0), (6.0, 4.0)),
                arc(p, (6.0, 6.0), 2.0, 180.0, 270.0),
                seg(p, (4.0, 6.0), (4.0, 18.0)),
                arc(p, (6.0, 18.0), 2.0, 90.0, 180.0),
                seg(p, (6.0, 20.0), (18.0, 20.0)),
                arc(p, (18.0, 18.0), 2.0, 0.0, 90.0),
                seg(p, (20.0, 18.0), (20.0, 12.0)),
            ];
            let pencil = poly(p, &[(20.5, 6.5), (12.0, 15.0), (8.0, 16.0), (9.0, 12.0), (17.5, 3.5)], false)
                .min(arc(p, (19.0, 5.0), 2.12, 225.0, 405.0));
            frame.into_iter().fold(pencil, f32::min) - 0.9
        }
        Glyph::Plus => seg(p, (12.0, 5.0), (12.0, 19.0)).min(seg(p, (5.0, 12.0), (19.0, 12.0))) - 1.1,
        Glyph::Smiley => (ring(p, (12.0, 12.0), 9.0).min(arc(p, (12.0, 10.44), 4.06, 30.0, 150.0)) - 0.9)
            .min(disc(p, (9.0, 10.0), 1.3))
            .min(disc(p, (15.0, 10.0), 1.3)),
        Glyph::Disc => disc(p, (12.0, 12.0), 12.0),
        Glyph::Heart => disc(p, (7.6, 9.6), 4.8)
            .min(disc(p, (16.4, 9.6), 4.8))
            .min(convex(p, &[(3.2, 11.6), (20.8, 11.6), (12.0, 21.0)])),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tail_hooks_out_to_a_point_at_the_bottom() {
        // Inside the bubble's corner, filled; past the edge only near the
        // bottom; the tip reaches the right edge on the last row.
        assert!(in_tail(12.0, 19.0));
        assert!(!in_tail(18.0, 12.0));
        assert!(in_tail(19.0, 19.9));
        assert!(!in_tail(1.0, 19.0));
    }

    #[test]
    fn icons_have_ink_and_space() {
        for g in [Glyph::Search, Glyph::Compose, Glyph::Plus, Glyph::Smiley, Glyph::Heart, Glyph::Disc] {
            let img = render(g, 40, 40);
            let ink = img.pixels().filter(|p| p.0[3] > 128).count();
            assert!(ink > 40 && ink < 1300, "{g:?}: {ink}");
        }
    }
}
