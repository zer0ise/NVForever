//! Draws a model (`crate::model_read`) as a picture, on the processor: no graphics driver is
//! asked, so it looks the same on every PC. The picture is cut in bands, one after another for
//! each thread. Light comes from beside the viewer, so whatever is turned to them is lit.

use crate::model_read::{cross, dot, sub, unit, Blend, Model, Part, V3};
use std::sync::{Mutex, PoisonError};

/// Where a model is looked at from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Round it and over it, in radians.
    pub round: f32,
    pub over: f32,
    /// 1 shows all of it, more comes closer.
    pub close: f32,
}

impl View {
    pub const START: View = View { round: 0.6, over: 0.35, close: 1.0 };

    /// Turned by a drag of so many points.
    pub fn turned(self, x: f32, y: f32) -> View {
        const EACH: f32 = 0.01;
        View { round: (self.round - x * EACH) % std::f32::consts::TAU, over: (self.over + y * EACH).clamp(-1.55, 1.55), ..self }
    }

    pub fn closer(self, by: f32) -> View {
        View { close: (self.close * by).clamp(0.4, 12.0), ..self }
    }
}

/// Half of what is seen from side to side, as an angle.
const HALF: f32 = 0.32;

/// The model as it stands before the viewer.
struct Eye {
    at: V3,
    right: V3,
    up: V3,
    ahead: V3,
    /// Points on the page for a slope of 1, and the middle of the page.
    scale: f32,
    middle: [f32; 2],
    /// Nothing nearer than this is drawn.
    nearest: f32,
}

impl Eye {
    fn new(model: &Model, view: &View, wide: usize, tall: usize) -> Eye {
        let (round, over) = (view.round.sin_cos(), view.over.sin_cos());
        let back = [round.0 * over.1, round.1 * over.1, over.0];
        let ahead = back.map(|v| -v);
        let right = unit(cross(ahead, [0.0, 0.0, 1.0]));
        let far = model.radius / HALF.sin() * 1.02 / view.close;
        let at = std::array::from_fn(|c| model.middle[c] + back[c] * far);
        Eye { at, right, up: cross(right, ahead), ahead, scale: wide.min(tall) as f32 / 2.0 / HALF.tan(), middle: [wide as f32 / 2.0, tall as f32 / 2.0], nearest: (far * 0.02).max(model.radius * 1e-3) }
    }

    /// Right, up and ahead of the eye.
    fn sees(&self, p: V3) -> V3 {
        let d = sub(p, self.at);
        [dot(d, self.right), dot(d, self.up), dot(d, self.ahead)]
    }

    fn on_page(&self, p: V3) -> [f32; 2] {
        [self.middle[0] + p[0] / p[2] * self.scale, self.middle[1] - p[1] / p[2] * self.scale]
    }
}

/// A corner of what is left of a triangle: where the eye sees it, and how much of each of the
/// triangle's own corners it has.
#[derive(Clone, Copy)]
struct Corner {
    p: V3,
    of: V3,
}

/// The part of a triangle that is far enough from the eye, up to four corners.
fn cut(points: [V3; 3], nearest: f32) -> ([Corner; 4], usize) {
    let own: [Corner; 3] = std::array::from_fn(|i| Corner { p: points[i], of: std::array::from_fn(|k| if k == i { 1.0 } else { 0.0 }) });
    let mut out = [own[0]; 4];
    let mut n = 0;
    for i in 0..3 {
        let (a, b) = (own[i], own[(i + 1) % 3]);
        if a.p[2] >= nearest {
            out[n] = a;
            n += 1;
        }
        if (a.p[2] >= nearest) != (b.p[2] >= nearest) {
            let t = (nearest - a.p[2]) / (b.p[2] - a.p[2]);
            let mix = |a: V3, b: V3| std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t);
            out[n] = Corner { p: mix(a.p, b.p), of: mix(a.of, b.of) };
            n += 1;
        }
    }
    (out, n)
}

/// Rows of the picture from `top` on, with how near what is drawn there is (1 over the distance).
struct Band<'a> {
    top: usize,
    wide: usize,
    colours: &'a mut [[f32; 3]],
    near: Vec<f32>,
}

/// A triangle's texture directions, and how much of the texture a pixel has.
struct Skin {
    along: V3,
    down: V3,
    flat: bool,
}

struct Light {
    main: V3,
    side: V3,
    up: V3,
    eye: V3,
}

impl Light {
    fn shade(&self, part: &Part, t: [u32; 3], of: V3, skin: &Skin, share: f32, facing: f32) -> Option<([f32; 3], f32)> {
        let look = &part.look;
        let mix2 = |v: &[[f32; 2]]| -> [f32; 2] { std::array::from_fn(|c| (0..3).map(|i| v[t[i] as usize][c] * of[i]).sum()) };
        let mix3 = |v: &[V3]| -> V3 { std::array::from_fn(|c| (0..3).map(|i| v[t[i] as usize][c] * of[i]).sum()) };
        let uv = mix2(&part.uvs);
        let [mut r, mut g, mut b, mut a] = look.picture.as_ref().map_or([0.62, 0.62, 0.62, 1.0], |p| p.at(p.level(share), uv));
        if !part.colours.is_empty() {
            let c: [f32; 4] = std::array::from_fn(|c| (0..3).map(|i| part.colours[t[i] as usize][c] * of[i]).sum());
            (r, g, b) = (r * c[0], g * c[1], b * c[2]);
            if look.vertex_alpha {
                a *= c[3];
            }
        }
        if look.cut.is_some_and(|cut| a < cut.max(1.0 / 255.0)) {
            return None;
        }
        let alpha = if look.blend == Blend::Solid { 1.0 } else { (a * look.opacity).clamp(0.0, 1.0) };
        if alpha <= 0.0 {
            return None;
        }
        if !look.lit {
            return Some(([r, g, b], alpha));
        }
        let mut n = unit(mix3(&part.normals)).map(|v| v * facing);
        let mut shine = 1.0;
        if let Some(bumps) = look.bumps.as_ref().filter(|_| !skin.flat) {
            let [x, y, z, gloss] = bumps.at(bumps.level(share), uv);
            let (x, y, z) = (x * 2.0 - 1.0, y * 2.0 - 1.0, z * 2.0 - 1.0);
            // Along the surface, square to its own normal.
            let level = |v: V3| {
                let d = dot(v, n);
                unit([v[0] - n[0] * d, v[1] - n[1] * d, v[2] - n[2] * d])
            };
            let (along, down) = (level(skin.along), level(skin.down));
            n = unit(std::array::from_fn(|c| along[c] * x + down[c] * y + n[c] * z.max(0.05)));
            shine = gloss;
        }
        let light = 0.40 + 0.10 * dot(n, self.up) + 0.78 * dot(n, self.main).max(0.0) + 0.16 * dot(n, self.side).max(0.0);
        let mut out = [r * light, g * light, b * light];
        if look.shiny > 0.0 {
            let half = unit(std::array::from_fn(|c| self.main[c] + self.eye[c]));
            let spark = dot(n, half).max(0.0).powf(look.shiny.clamp(2.0, 120.0)) * shine * 0.35;
            out = out.map(|v| v + spark);
        }
        if let Some(glow) = &look.glow {
            let g = glow.at(glow.level(share), uv);
            out = std::array::from_fn(|c| out[c] + g[c] * [r, g[1], b][c].max(0.25));
        }
        Some((out, alpha))
    }
}

impl Band<'_> {
    fn triangle(&mut self, eye: &Eye, light: &Light, part: &Part, seen: &[V3], t: [u32; 3]) {
        let points = t.map(|i| seen[i as usize]);
        if points.iter().all(|p| p[2] < eye.nearest) {
            return;
        }
        let away = dot(cross(sub(points[1], points[0]), sub(points[2], points[0])), points[0]);
        // The eye's own axes are left-handed: what turns to it has its corners the other way.
        let facing = if away > 0.0 { 1.0 } else { -1.0 };
        if away == 0.0 || (facing < 0.0 && !part.look.both_sides) {
            return;
        }
        let (corners, n) = cut(points, eye.nearest);
        let bottom = self.top + self.near.len() / self.wide;
        let page: [[f32; 2]; 4] = std::array::from_fn(|i| if i < n { eye.on_page(corners[i].p) } else { [0.0; 2] });
        let (low, high) = page[..n].iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[1]), h.max(p[1])));
        if n < 3 || high < self.top as f32 || low >= bottom as f32 {
            return;
        }
        // How the texture lies on it.
        let [a, b, c] = t.map(|i| part.points[i as usize]);
        let [ua, ub, uc] = t.map(|i| part.uvs[i as usize]);
        let (e1, e2) = (sub(b, a), sub(c, a));
        let (d1, d2) = ([ub[0] - ua[0], ub[1] - ua[1]], [uc[0] - ua[0], uc[1] - ua[1]]);
        let turn = d1[0] * d2[1] - d1[1] * d2[0];
        let sign = turn.signum();
        let skin = Skin { along: std::array::from_fn(|k| (e1[k] * d2[1] - e2[k] * d1[1]) * sign), down: std::array::from_fn(|k| (e2[k] * d1[0] - e1[k] * d2[0]) * sign), flat: turn.abs() < 1e-12 };
        let area = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        for k in 1..n - 1 {
            let (cs, ps) = ([corners[0], corners[k], corners[k + 1]], [page[0], page[k], page[k + 1]]);
            let whole = area(ps[0], ps[1], ps[2]);
            // A point just on the line between two triangles is in one of them, not both.
            let mine: [bool; 3] = std::array::from_fn(|i| {
                let (from, to) = (ps[(i + 1) % 3], ps[(i + 2) % 3]);
                let (x, y) = ((to[0] - from[0]) * whole, (to[1] - from[1]) * whole);
                y > 0.0 || (y == 0.0 && x < 0.0)
            });
            if whole.abs() < 1e-6 || !whole.is_finite() {
                continue;
            }
            let share = turn.abs() / whole.abs();
            let range = |c: usize, from: usize, to: usize| {
                let (l, h) = ps.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[c]), h.max(p[c])));
                (((l - 0.5).ceil().max(from as f32)) as usize, ((h - 0.5).floor() + 1.0).clamp(0.0, to as f32) as usize)
            };
            let ((x0, x1), (y0, y1)) = (range(0, 0, self.wide), range(1, self.top, bottom));
            let over = cs.map(|c| 1.0 / c.p[2]);
            for y in y0..y1 {
                for x in x0..x1 {
                    let at = [x as f32 + 0.5, y as f32 + 0.5];
                    let w = [area(ps[1], ps[2], at) / whole, area(ps[2], ps[0], at) / whole, area(ps[0], ps[1], at) / whole];
                    if (0..3).any(|j| w[j] < 0.0 || (w[j] == 0.0 && !mine[j])) {
                        continue;
                    }
                    let near = w[0] * over[0] + w[1] * over[1] + w[2] * over[2];
                    let i = (y - self.top) * self.wide + x;
                    if near * if part.look.on_top { 1.0005 } else { 1.0 } <= self.near[i] {
                        continue;
                    }
                    let of: V3 = std::array::from_fn(|c| (0..3).map(|j| w[j] * over[j] * cs[j].of[c]).sum::<f32>() / near);
                    let Some((colour, alpha)) = light.shade(part, t, of, &skin, share, facing) else { continue };
                    let behind = self.colours[i];
                    self.colours[i] = match part.look.blend {
                        Blend::Solid => colour,
                        Blend::Over => std::array::from_fn(|c| behind[c] + (colour[c] - behind[c]) * alpha),
                        Blend::Add => std::array::from_fn(|c| behind[c] + colour[c] * alpha),
                    };
                    if part.look.blend == Blend::Solid {
                        self.near[i] = near;
                    }
                }
            }
        }
    }
}

/// The picture, four bytes a pixel. `fine` draws it at twice the size first, for smooth edges.
pub fn draw(model: &Model, view: &View, wide: usize, tall: usize, fine: bool) -> Vec<u8> {
    let times = if fine { 2 } else { 1 };
    let (w, h) = (wide.max(1) * times, tall.max(1) * times);
    let eye = Eye::new(model, view, w, h);
    let from = |right: f32, up: f32, back: f32| unit(std::array::from_fn(|c| eye.right[c] * right + eye.up[c] * up - eye.ahead[c] * back));
    let light = Light { main: from(-0.45, 0.65, 0.8), side: from(0.9, 0.1, 0.3), up: [0.0, 0.0, 1.0], eye: from(0.0, 0.0, 1.0) };
    let seen: Vec<Vec<V3>> = model.parts.iter().map(|p| p.points.iter().map(|&p| eye.sees(p)).collect()).collect();
    // The solid ones, then the see-through ones from the back.
    let mut solid: Vec<usize> = (0..model.parts.len()).filter(|&i| model.parts[i].look.blend == Blend::Solid).collect();
    solid.sort_by_key(|&i| model.parts[i].look.on_top);
    let mut clear: Vec<(f32, usize, usize)> = Vec::new();
    for (i, part) in model.parts.iter().enumerate().filter(|(_, p)| p.look.blend != Blend::Solid) {
        clear.extend(part.triangles.iter().enumerate().map(|(n, t)| (t.iter().map(|&v| seen[i][v as usize][2]).sum::<f32>(), i, n)));
    }
    clear.sort_by(|a, b| b.0.total_cmp(&a.0));
    let behind = crate::viewer::BEHIND.map(|v| f32::from(v) / 255.0);
    let mut colours = vec![behind; w * h];
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 12);
    let rows = h.div_ceil(threads * 4).max(1);
    let bands = Mutex::new(colours.chunks_mut(rows * w).enumerate());
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let next = bands.lock().unwrap_or_else(PoisonError::into_inner).next();
                let Some((n, colours)) = next else { break };
                let mut band = Band { top: n * rows, wide: w, near: vec![0.0; colours.len()], colours };
                for &i in &solid {
                    for &t in &model.parts[i].triangles {
                        band.triangle(&eye, &light, &model.parts[i], &seen[i], t);
                    }
                }
                for &(_, i, n) in &clear {
                    band.triangle(&eye, &light, &model.parts[i], &seen[i], model.parts[i].triangles[n]);
                }
            });
        }
    });
    let mut out = Vec::with_capacity(wide * tall * 4);
    for y in 0..h / times {
        for x in 0..w / times {
            let mut sum = [0.0f32; 3];
            for (dy, dx) in (0..times).flat_map(|dy| (0..times).map(move |dx| (dy, dx))) {
                let c = colours[(y * times + dy) * w + x * times + dx];
                for k in 0..3 {
                    sum[k] += c[k].clamp(0.0, 1.0);
                }
            }
            let each = 255.0 / (times * times) as f32;
            out.extend(sum.map(|v| (v * each).round() as u8));
            out.push(255);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model_read::{Look, Texture};
    use std::sync::Arc;

    /// A square facing the start of the round, `far` behind the middle, of one colour.
    fn square(colour: [u8; 4], far: f32, look: Look) -> Part {
        let y = -far;
        let points = vec![[-1.0, y, -1.0], [1.0, y, -1.0], [1.0, y, 1.0], [-1.0, y, 1.0]];
        let picture = Some(Arc::new(Texture::from_pixels(1, 1, vec![colour])));
        Part { points, normals: vec![[0.0, 1.0, 0.0]; 4], uvs: vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]], colours: Vec::new(), triangles: vec![[0, 2, 1], [0, 3, 2]], look: Look { picture, lit: false, ..look } }
    }

    fn middle(parts: Vec<Part>, view: View) -> [u8; 3] {
        let model = Model { parts, middle: [0.0; 3], radius: 1.5, textures: 0, missing: Vec::new() };
        let out = draw(&model, &view, 40, 30, false);
        assert_eq!(out.len(), 40 * 30 * 4);
        let i = (15 * 40 + 20) * 4;
        [out[i], out[i + 1], out[i + 2]]
    }

    const FRONT: View = View { round: 0.0, over: 0.0, close: 1.0 };
    const RED: [u8; 4] = [200, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 200, 128];

    #[test]
    fn the_nearer_one_is_seen_and_a_back_is_not() {
        let solid = |c, far| square(c, far, Look::default());
        assert_eq!(middle(vec![solid(RED, 0.0), solid(BLUE, 0.5)], FRONT), [200, 0, 0]);
        assert_eq!(middle(vec![solid(BLUE, 0.5), solid(RED, 0.0)], FRONT), [200, 0, 0]);
        let back = View { round: std::f32::consts::PI, ..FRONT };
        assert_eq!(middle(vec![solid(RED, 0.0)], back), crate::viewer::BEHIND);
        assert_eq!(middle(vec![square(RED, 0.0, Look { both_sides: true, ..Look::default() })], back), [200, 0, 0]);
    }

    #[test]
    fn see_through_parts_mix_with_what_is_behind_them() {
        let over = square(BLUE, 0.0, Look { blend: Blend::Over, ..Look::default() });
        // In front of the red one, though it comes first in the file.
        let seen = middle(vec![over, square(RED, 0.5, Look::default())], FRONT);
        assert!(seen[0].abs_diff(100) < 3 && seen[2].abs_diff(100) < 3, "{seen:?}");
        let cut = square(BLUE, 0.0, Look { cut: Some(0.9), ..Look::default() });
        assert_eq!(middle(vec![cut, square(RED, 0.5, Look::default())], FRONT), [200, 0, 0]);
        let add = square([0, 0, 200, 255], 0.0, Look { blend: Blend::Add, ..Look::default() });
        assert_eq!(middle(vec![add, square(RED, 0.5, Look::default())], FRONT), [200, 0, 200]);
    }

    #[test]
    fn coming_very_close_cuts_what_is_beside_the_eye() {
        let floor = Part { points: vec![[-9.0, -9.0, 0.0], [9.0, -9.0, 0.0], [9.0, 9.0, 0.0], [-9.0, 9.0, 0.0]], normals: vec![[0.0, 0.0, 1.0]; 4], ..square(RED, 0.0, Look { both_sides: true, ..Look::default() }) };
        let model = Model { parts: vec![floor], middle: [0.0; 3], radius: 1.0, textures: 0, missing: Vec::new() };
        let out = draw(&model, &View { round: 0.3, over: 0.1, close: 12.0 }, 40, 30, true);
        assert!(out.chunks(4).any(|p| p[0] == 200) && out.len() == 40 * 30 * 4);
    }

    #[test]
    fn a_drag_turns_it_and_never_over_the_top() {
        assert!(View::START.turned(50.0, 0.0).round < View::START.round);
        assert!(View::START.turned(0.0, 9999.0).over < 1.56);
        assert_eq!(View::START.closer(1000.0).close, 12.0);
    }
}
