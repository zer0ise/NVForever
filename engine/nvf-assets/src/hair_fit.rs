//! Full hair under a hat [design]. The game swaps a head of hair for its flat `Hat` shape
//! under anything on the Hat slot (docs/spec-notes/actors.md §2.4). Under a hat, a headband
//! or a mask (`fnv_actor::resolve::sits_on_hair`) the full hair is drawn instead, with what
//! would come through the headwear drawn in to just under it.
//!
//! The headwear is measured once per wearer as distances from the middle of the skull
//! ([`Shell`]): how far out it lies in each direction. A strand further out than that in its
//! own direction comes in to under it, the ones beneath keep their order, and the change
//! eases off over [`EASE`] past the headwear's edge. None of it goes into the scalp, which
//! would show through at the edge, unless the headwear itself lies that close. Hair in a direction with no headwear
//! (below a brim, through a sun visor's open top) stays as it is. The fitted mesh is an
//! ordinary one: nothing is done per frame.

use std::sync::Arc;

use bevy::asset::Assets;
use bevy::math::{Affine3A, Vec3};
use bevy::mesh::{skinning::SkinnedMeshInverseBindposes, Mesh, VertexAttributeValues};

use crate::actor::{mesh_indices_u32, rigid_part_frame, PartShape, PartUse, PreparedPart, PreparedSkeleton, DEFAULT_RIGID_BONE};

/// The middle of the skull in the head bone's own space, whose x axis points up
/// [observed: the race head models lie around it].
pub const SKULL: Vec3 = Vec3::new(6.0, 0.5, 0.0);
/// Cells along each side of each of the six faces of the map of directions.
const SIDE: usize = 48;
/// The gap kept between hair and headwear, game units.
const GAP: f32 = 0.2;
/// How far hair stays off the scalp, and at the least off the headwear where the two are
/// closer together than that.
const OFF_SCALP: f32 = 0.35;
const OFF_HAT: f32 = 0.08;
/// Headwear nearer the middle of the skull than this is inside the head (a lining, a strap).
const INSIDE: f32 = 3.0;
/// Headwear this far below the middle of the skull is round the neck (a collar, a bandana's
/// tails), where hair falls over it.
const NECK: f32 = -4.5;
/// How far past the headwear's edge, in radians, the hair is still drawn in a little.
const EASE: f32 = 0.35;
/// The outer part of the room under the headwear that takes the hair from outside it.
const SOFT: f32 = 0.12;

/// How far out the headwear lies from the skull's middle, by direction.
pub struct Shell {
    cells: Vec<f32>,
}

/// The directions looked at around one: how far aside on two axes, and how many times the
/// headwear's distance there is the room here.
fn around() -> [[f32; 3]; RINGS * SPOKES] {
    std::array::from_fn(|i| {
        let (ring, k) = (i / SPOKES + 1, i % SPOKES);
        // The first ring is the headwear itself: its cells are as coarse as that.
        let past = (ring - 1) as f32 / (RINGS - 1) as f32;
        let (s, c) = (std::f32::consts::TAU * (k as f32 + 0.5 * (ring % 2) as f32) / SPOKES as f32).sin_cos();
        let aside = (EASE * ring as f32 / RINGS as f32).tan();
        [c * aside, s * aside, 1.0 + past * past]
    })
}

/// The cell of the direction `d`.
fn cell(d: Vec3) -> usize {
    let a = d.abs();
    let (face, u, v, m) = if a.x >= a.y && a.x >= a.z {
        (usize::from(d.x < 0.0), d.y, d.z, a.x)
    } else if a.y >= a.z {
        (2 + usize::from(d.y < 0.0), d.x, d.z, a.y)
    } else {
        (4 + usize::from(d.z < 0.0), d.x, d.y, a.z)
    };
    let at = |t: f32| (((t / m.max(f32::EPSILON) + 1.0) * 0.5 * SIDE as f32) as usize).min(SIDE - 1);
    (face * SIDE + at(v)) * SIDE + at(u)
}

impl Default for Shell {
    fn default() -> Self {
        Shell { cells: vec![f32::INFINITY; 6 * SIDE * SIDE] }
    }
}

impl Shell {
    /// Add a shape of the headwear: its points and triangles, and the way from its own space
    /// to the head bone's.
    pub fn add(&mut self, to_head: &Affine3A, points: &[[f32; 3]], triangles: &[u32]) {
        let points: Vec<Vec3> = points.iter().map(|&p| to_head.transform_point3(Vec3::from(p)) - SKULL).collect();
        for t in triangles.chunks_exact(3) {
            let Some([a, b, c]) = corners(&points, t) else { continue };
            // Points over the triangle closer together than the cells are wide there.
            let near = a.length().min(b.length()).min(c.length()).max(INSIDE);
            let long = a.distance(b).max(b.distance(c)).max(c.distance(a));
            let steps = ((long / near) * SIDE as f32).ceil().clamp(1.0, 4.0 * SIDE as f32) as usize;
            for i in 0..=steps {
                for j in 0..=steps - i {
                    let (u, v) = (i as f32 / steps as f32, j as f32 / steps as f32);
                    let p = a + (b - a) * u + (c - a) * v;
                    let r = p.length();
                    if r > INSIDE && p.x > NECK {
                        let at = &mut self.cells[cell(p)];
                        *at = at.min(r);
                    }
                }
            }
        }
    }

    /// Whether nothing was measured.
    pub fn is_empty(&self) -> bool {
        self.cells.iter().all(|r| r.is_infinite())
    }

    /// The room for hair in the direction `d` (a unit vector): up to the headwear there, and
    /// opening out past its edge.
    fn room(&self, d: Vec3, around: &[[f32; 3]; RINGS * SPOKES]) -> f32 {
        let (x, y) = d.any_orthonormal_pair();
        around.iter().fold(self.cells[cell(d)], |room, &[u, v, more]| room.min(self.cells[cell(d + x * u + y * v)] * more)) - GAP
    }

    /// Draw in what comes through the headwear, down to `scalp` (the head measured the same
    /// way; empty when unknown) at the furthest; `to_head` leads from the hair's space to the
    /// head bone's. How many points moved.
    pub fn fit(&self, scalp: &Shell, to_head: &Affine3A, points: &mut [[f32; 3]]) -> usize {
        let back = to_head.inverse();
        if self.is_empty() || !back.is_finite() {
            return 0;
        }
        // No hair nearer than this is touched, whatever its direction.
        let near = (self.cells.iter().copied().fold(f32::INFINITY, f32::min) - GAP) * (1.0 - SOFT);
        let around = around();
        let mut moved = 0;
        for p in points {
            let at = to_head.transform_point3(Vec3::from(*p)) - SKULL;
            let r = at.length();
            let Some(d) = at.try_normalize().filter(|_| r > near) else { continue };
            let room = self.room(d, &around);
            let soft = room * SOFT;
            let over = r - (room - soft);
            if room.is_infinite() || over <= 0.0 {
                continue;
            }
            // Further out stays further out, never past the room.
            let under = room - soft * (-over / soft.max(f32::EPSILON)).exp();
            let skin = Some(scalp.cells[cell(d)]).filter(|r| r.is_finite()).map_or(0.0, |r| r + OFF_SCALP);
            let r = under.max(skin.min(self.cells[cell(d)] - OFF_HAT)).min(r);
            *p = back.transform_point3(SKULL + d * r).to_array();
            moved += 1;
        }
        moved
    }
}

/// The way from a shape's own space to the head bone's: a rigid shape's place on the bone, a
/// skinned one's bind pose there. `None` for a shape that does not hang from the head.
fn to_head(skel: &PreparedSkeleton, part: &PreparedPart, s: &PartShape, binds: &Assets<SkinnedMeshInverseBindposes>) -> Option<Affine3A> {
    match &s.skin {
        None if part.attach_bone().eq_ignore_ascii_case(DEFAULT_RIGID_BONE) => {
            let bone = *skel.by_name.get(part.attach_bone())?;
            Some(rigid_part_frame(skel, bone, part) * s.transform)
        }
        None => None,
        Some((poses, bones)) => {
            let joint = bones.iter().position(|b| b.eq_ignore_ascii_case(DEFAULT_RIGID_BONE))?;
            Some(Affine3A::from_mat4(*binds.get(poses)?.get(joint)?))
        }
    }
}

/// A shape that is drawn, not a dismemberment cap or one hidden in the file.
fn drawn(s: &PartShape) -> bool {
    !s.cap && !s.initial_hidden && s.hidden_ancestors.is_empty()
}

/// Measure a worn piece; `shaped` holds its shapes' points where FaceGen moved them.
pub fn measure(shell: &mut Shell, skel: &PreparedSkeleton, part: &PreparedPart, shaped: &[Option<Arc<Vec<[f32; 3]>>>], binds: &Assets<SkinnedMeshInverseBindposes>) {
    for (i, s) in part.shapes.iter().enumerate().filter(|(_, s)| drawn(s)) {
        let Some(to_head) = to_head(skel, part, s, binds) else { continue };
        let Some(VertexAttributeValues::Float32x3(own)) = s.cpu.attribute(Mesh::ATTRIBUTE_POSITION) else { continue };
        let points = shaped.get(i).and_then(Option::as_ref).map_or(own, |p| p.as_ref());
        shell.add(&to_head, points, &mesh_indices_u32(&s.cpu));
    }
}

/// Fit the shapes of the hair `u` that are drawn, each with a mesh of its own.
pub fn fit_part(shell: &Shell, scalp: &Shell, skel: &PreparedSkeleton, u: &mut PartUse, meshes: &mut Assets<Mesh>, binds: &Assets<SkinnedMeshInverseBindposes>) {
    let part = u.part.clone();
    for (i, s) in part.shapes.iter().enumerate().filter(|(_, s)| drawn(s)) {
        if s.name.as_ref().is_some_and(|n| u.hidden_shapes.iter().any(|h| h.eq_ignore_ascii_case(n))) {
            continue;
        }
        let Some(to_head) = to_head(skel, &part, s, binds) else { continue };
        let mut mesh = u.meshes.get(i).and_then(Option::as_ref).and_then(|h| meshes.get(h)).unwrap_or(&s.cpu).clone();
        let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION) else { continue };
        if shell.fit(scalp, &to_head, points) == 0 {
            continue;
        }
        let shaped = Arc::new(points.clone());
        u.meshes.resize(part.shapes.len(), None);
        u.shaped.resize(part.shapes.len(), None);
        u.meshes[i] = Some(meshes.add(mesh));
        u.shaped[i] = Some(shaped);
    }
}

const RINGS: usize = 5;
const SPOKES: usize = 8;

/// A triangle's corners; `None` for one that names a point the shape lacks or is not finite.
fn corners(points: &[Vec3], t: &[u32]) -> Option<[Vec3; 3]> {
    let at = |i: u32| points.get(i as usize).copied().filter(|p| p.is_finite());
    Some([at(t[0])?, at(t[1])?, at(t[2])?])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cap: the upper half of a ball of radius 8 around the skull's middle.
    fn cap() -> Shell {
        let (mut points, mut triangles) = (Vec::new(), Vec::new());
        for i in 0..=8u32 {
            for k in 0..16u32 {
                let (up, round) = (std::f32::consts::FRAC_PI_2 * i as f32 / 8.0, std::f32::consts::TAU * k as f32 / 16.0);
                points.push((SKULL + 8.0 * Vec3::new(up.cos(), up.sin() * round.cos(), up.sin() * round.sin())).to_array());
                if i < 8 {
                    let (a, b) = (i * 16 + k, i * 16 + (k + 1) % 16);
                    triangles.extend([a, b, a + 16, b, b + 16, a + 16]);
                }
            }
        }
        let mut shell = Shell::default();
        shell.add(&Affine3A::IDENTITY, &points, &triangles);
        shell
    }

    fn out(points: &[[f32; 3]]) -> Vec<f32> {
        points.iter().map(|&p| Vec3::from(p).distance(SKULL)).collect()
    }

    /// Hair through the crown comes in under it in the order it was, hair already under it
    /// and hair well below the edge stay.
    #[test]
    fn hair_through_a_cap_comes_in_under_it() {
        let up = Vec3::new(1.0, 0.3, 0.2).normalize();
        let mut hair = [12.0, 9.0, 5.0].map(|r| (SKULL + up * r).to_array()).to_vec();
        hair.push((SKULL + Vec3::new(-9.0, 7.0, 0.0)).to_array());
        let was = hair.clone();
        assert_eq!(cap().fit(&Shell::default(), &Affine3A::IDENTITY, &mut hair), 2);
        let r = out(&hair);
        assert!(r[1] < r[0] && r[0] < 8.0 && r[1] > 7.0, "{r:?}");
        assert_eq!(hair[2..], was[2..]);
    }

    /// The hair stops at the scalp, and still under a hat that lies closer than that.
    #[test]
    fn the_scalp_stops_it() {
        let ball = |r: f32| {
            let mut s = Shell::default();
            s.cells.fill(r);
            s
        };
        let fit = |hat: f32, scalp: f32| {
            let mut hair = [(SKULL + Vec3::X * 9.0).to_array()];
            ball(hat).fit(&ball(scalp), &Affine3A::IDENTITY, &mut hair);
            out(&hair)[0]
        };
        assert!((fit(8.0, 7.8) - 7.92).abs() < 0.01, "between the two");
        assert!((fit(8.0, 8.5) - 7.92).abs() < 0.01, "a hat inside the scalp still covers it");
        assert!(fit(8.0, 5.0) < 7.81);
    }

    /// Just past the edge the hair is drawn in a little, less with the distance.
    #[test]
    fn it_eases_off_past_the_edge() {
        let at = |below: f32| {
            let mut hair = [(SKULL + 11.0 * Vec3::new(-below.sin(), below.cos(), 0.0)).to_array()];
            cap().fit(&Shell::default(), &Affine3A::IDENTITY, &mut hair);
            out(&hair)[0]
        };
        let (near, far, clear) = (at(0.12), at(0.25), at(0.5));
        assert!(near < far && far < clear + 0.01, "{near} {far} {clear}");
        assert!((clear - 11.0).abs() < 0.01);
    }

    /// The hair's own space may differ from the head bone's; broken headwear does nothing.
    #[test]
    fn spaces_and_broken_headwear() {
        let turn = Affine3A::from_rotation_y(1.0) * Affine3A::from_translation(Vec3::new(1.0, 2.0, 3.0));
        let mut hair = [turn.inverse().transform_point3(SKULL + Vec3::X * 12.0).to_array()];
        assert_eq!(cap().fit(&Shell::default(), &turn, &mut hair), 1);
        assert!(turn.transform_point3(Vec3::from(hair[0])).distance(SKULL) < 8.0);
        let mut shell = Shell::default();
        shell.add(&Affine3A::IDENTITY, &[[f32::NAN; 3], [9.0; 3]], &[0, 1, 1, 0, 1, 7]);
        assert!(shell.is_empty());
        assert_eq!(shell.fit(&Shell::default(), &Affine3A::IDENTITY, &mut [[20.0; 3]]), 0);
    }
}
