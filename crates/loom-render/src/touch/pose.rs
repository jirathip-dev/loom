use super::carry::carried;
use super::near::{Body, On, Open};
use super::thing::{Form, Pile, Rest, Spot, Touchable, areas, corners_of, triangles_of};
use super::tree::off;
use super::triangle::{Triangle, across, edges, least_stretch, over, thin};
use super::{NEAR, narrow};
use crate::material::finite_unit;
use crate::scene::BLINK_REACH;
use crate::wind::Air;
use crate::{Bounds, Instance, Scene, Skin, Vertex};
use glam::{DMat3, DVec3, Mat3, Mat4, Vec2, Vec3};
use std::sync::Arc;

const FURTHEST: f32 = 1e6;
const STEEPEST: f32 = 4.0;
const LONGER: f64 = 1.2;

/// A spot in a pose: where it is, the way the surface faces there, one long, and how many metres a second it moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpotAt {
    pub at: Vec3,
    pub faces: Vec3,
    /// Nothing for a pose that was not told what came before it (`Posed::after`).
    pub moves: Vec3,
}

#[derive(Clone, Debug)]
pub(super) struct Layer {
    form: Arc<Form>,
    ground: bool,
    pub solid: bool,
    triangles: Vec<Triangle>,
    boxes: Vec<Bounds>,
    pub round: f32,
    pile: Option<Arc<Pile>>,
}

#[derive(Clone, Debug)]
struct Before {
    skin: Arc<Layer>,
    axes: DMat3,
    seconds: f32,
}

/// A thing in one pose, in the world, ready to be touched.
#[derive(Clone, Debug)]
pub struct Posed {
    thing: Touchable,
    axes: DMat3,
    normals: Vec<Vec3>,
    skin: Arc<Layer>,
    tips: Option<Layer>,
    before: Option<Before>,
}

fn bend(palette: &[Mat4], skin: Skin, of: impl Fn(&Mat4) -> Mat4) -> Mat4 {
    let bone = |joint: u8| {
        let own = palette.get(usize::from(joint)).copied();
        of(&own.filter(Mat4::is_finite).unwrap_or(Mat4::IDENTITY))
    };
    let pulls = skin.joints.iter().zip(skin.weights);
    pulls.fold(Mat4::ZERO, |sum, (joint, weight)| {
        sum + bone(*joint) * weight
    })
}

fn unit(of: Vec3, other: Vec3) -> Vec3 {
    if of.length_squared() > 1e-20 {
        of.normalize()
    } else {
        other
    }
}

impl Layer {
    fn new(
        form: &Arc<Form>,
        [ground, solid]: [bool; 2],
        points: &[Vec3],
        round: f32,
    ) -> Option<Self> {
        let triangles = triangles_of(&form.faces, points);
        let boxes = form.tree.boxes(&triangles);
        let near = |at: Vec3| at.abs().max_element() <= FURTHEST;
        let sound = points.iter().all(|at| near(*at)) && round <= FURTHEST;
        (sound && !boxes.is_empty()).then(|| Self {
            form: form.clone(),
            ground,
            solid,
            triangles,
            boxes,
            round,
            pile: None,
        })
    }

    pub fn point(&self, on: On) -> DVec3 {
        let of = self.triangles.get(on.triangle);
        of.map_or(DVec3::ZERO, |of| over(of, on.share))
    }

    /// The place of the skin under one of the tips; one of the skin is its own.
    pub fn under(&self, on: On) -> On {
        let under = self.pile.as_ref();
        let under = under.and_then(|pile| pile.under.get(on.triangle));
        under.map_or(on, |under| under.at(on.share))
    }

    /// The way the triangle itself faces, nothing for one that is a line or a point.
    pub fn faces(&self, on: On) -> DVec3 {
        let of = self.triangles.get(on.triangle);
        let of = of.map(|of| (of, across(of)));
        let wide = of.filter(|(of, across)| !thin(of, *across));
        wide.map_or(DVec3::ZERO, |(_, across)| across.normalize_or_zero())
    }

    /// The way a triangle that is a line goes, nothing for any other.
    pub fn line(&self, on: On) -> DVec3 {
        let of = self.triangles.get(on.triangle);
        let ways = of
            .filter(|of| thin(of, across(of)))
            .map(|of| edges(of).map(|(from, to)| to - from));
        let long =
            |one: &DVec3, other: &DVec3| one.length_squared().total_cmp(&other.length_squared());
        let longest = ways.and_then(|ways| ways.into_iter().max_by(long));
        longest.unwrap_or_default().normalize_or_zero()
    }

    pub fn body(&self) -> Body<'_> {
        Body {
            tree: &self.form.tree,
            triangles: &self.triangles,
            boxes: &self.boxes,
            ground: self.ground,
        }
    }
}

fn ways_out(pile: &Pile, normals: &[Vec3]) -> Vec<Vec3> {
    let mut ways = vec![Vec3::ZERO; pile.area.len()];
    let own = || pile.places.iter().zip(normals);
    for (place, normal) in own() {
        if let Some(way) = ways.get_mut(*place) {
            *way += *normal;
        }
    }
    for way in &mut ways {
        *way = way.normalize_or_zero();
    }
    for (place, normal) in own().chain(own()) {
        if let Some(way) = ways.get_mut(*place).filter(|way| **way != Vec3::ZERO) {
            *way += *normal * (1.0 - way.dot(*normal)).max(0.0);
        }
    }
    for way in &mut ways {
        *way = way.clamp_length_max(STEEPEST);
    }
    ways
}

fn grown(still: &Triangle, now: &Triangle, size: f64) -> f64 {
    let most = least_stretch(still, now).max(size) * LONGER;
    let area = across(still).length() * most * most;
    across(now).length().min(area)
}

fn full(rest: &Rest, pile: &Pile, points: &[Vec3], normals: &[Vec3], size: f64) -> Vec<Vec3> {
    let ways = ways_out(pile, normals);
    let still = rest.points();
    let now = areas(&rest.form.faces, &pile.places, |face| {
        let [still, now] =
            [&still, points].map(|points| corners_of(points, face).map(Vec3::as_dvec3));
        grown(&still, &now, size)
    });
    let of = |list: &[f32], place: usize| list.get(place).copied().unwrap_or_default();
    let full = pile.places.iter().map(|&place| {
        let area = of(&pile.area, place);
        let stretch = if area > 0.0 {
            (of(&now, place) / area).sqrt()
        } else {
            1.0
        };
        ways.get(place).copied().unwrap_or_default() * stretch
    });
    full.collect()
}

fn lifted(pile: &Pile, points: &[Vec3], full: &[Vec3], tall: f32) -> Vec<Vec3> {
    let tips = pile.corners.iter().map(|tip| {
        let on = |of: &[Vec3]| over(&corners_of(of, tip.of).map(Vec3::as_dvec3), tip.share);
        (on(points) + on(full) * (tip.grown * f64::from(tall))).as_vec3()
    });
    tips.collect()
}

impl Touchable {
    /// The thing at `place`, bent by `palette`, one matrix a joint as in `Figure`. `None` for one with no triangle, or with a corner that is no number or over 1000 kilometres off.
    #[must_use]
    pub fn pose(&self, place: Mat4, palette: &[Mat4]) -> Option<Posed> {
        self.posed(&Instance::new(place, [1.0; 4]), palette)
    }

    /// The thing as `scene` draws it in `one`: with the wind's lean, its own sway and its blink too.
    #[must_use]
    pub fn drawn(&self, scene: &Scene, one: Instance, palette: &[Mat4]) -> Option<Posed> {
        self.posed(&Air::new(scene).bends(one.sanitized()), palette)
    }

    /// The thing at `place` as the caller bent it: `vertices` are its own, moved, in its own space; a hull has three a triangle, as `Touchable::hull` tells. `None` too when there are more or fewer of them.
    #[must_use]
    pub fn bent(&self, place: Mat4, vertices: &[Vertex]) -> Option<Posed> {
        let own = vertices
            .iter()
            .map(|one| (one.at.into(), one.normal.into()));
        let own: Vec<(Vec3, Vec3)> = own.collect();
        let same = own.len() == self.rest.vertices.len();
        let size = |i: usize| own.get(i).map_or(Vec3::ZERO, |(at, _)| at.abs());
        same.then(|| self.placed(place, &own, size)).flatten()
    }

    fn posed(&self, one: &Instance, palette: &[Mat4]) -> Option<Posed> {
        let lean = Vec2::from_angle(one.wobble);
        let lean = Vec3::new(lean.y, 0.0, lean.x) * one.sway;
        let still = self.rest.vertices.iter().enumerate();
        let own: Vec<(Vec3, Vec3)> = still
            .map(|(i, vertex)| {
                let (at, normal) = (Vec3::from(vertex.at), Vec3::from(vertex.normal));
                let (at, normal) = self.rest.skins.get(i).map_or((at, normal), |skin| {
                    let bend = bend(palette, *skin, |bone| *bone);
                    let turned = bend.transform_vector3(normal);
                    (bend.transform_point3(at), unit(turned, normal))
                });
                let [.., open] = vertex.colour;
                let shut = (1.0 - f32::from(open) / 255.0) * BLINK_REACH * finite_unit(one.blink);
                let at = at - normal * shut;
                let lift = at.y.max(0.0);
                (at + lean * lift * lift, normal)
            })
            .collect();
        let size = |i: usize| {
            let still = self.rest.vertices.get(i);
            let at = still.map_or(Vec3::ZERO, |vertex| vertex.at.into()).abs();
            let skin = self.rest.skins.get(i);
            let size = skin.map_or(at, |skin| {
                bend(palette, *skin, Mat4::abs).transform_point3(at)
            });
            let lift = size.y + BLINK_REACH;
            size + lean.abs() * lift * lift
        };
        self.placed(one.place, &own, size)
    }

    fn placed(
        &self,
        place: Mat4,
        own: &[(Vec3, Vec3)],
        terms: impl Fn(usize) -> Vec3,
    ) -> Option<Posed> {
        let rest = &self.rest;
        let axes = Mat3::from_mat4(place);
        let sound = |at: &Vec3| at.is_finite();
        let mut points: Vec<Vec3> = own
            .iter()
            .map(|(at, _)| place.transform_point3(*at))
            .collect();
        if !place.is_finite() || !points.iter().all(sound) {
            return None;
        }
        let normals: Vec<Vec3> = own.iter().map(|(_, n)| unit(axes * *n, Vec3::Y)).collect();
        let sides = [axes.x_axis, axes.y_axis, axes.z_axis].map(Vec3::length);
        let scale = sides.into_iter().fold(0.0, f32::max);
        let round = rest.round * scale;
        let still: Vec<Vec3> = own.iter().map(|(at, _)| *at).collect();
        let parted = rest.parted(&still, terms, NEAR / f64::from(scale));
        rest.weld(parted.as_deref(), &mut points);
        let kind = [rest.ground, rest.stays_solid(parted.as_deref())];
        let skin = Arc::new(Layer::new(&rest.form, kind, &points, round)?);
        let tips = match &self.fibres {
            None => None,
            Some(fibres) => {
                let pile = parted.filter(|_| round <= 0.0).map_or_else(
                    || fibres.whole.clone(),
                    |places| Pile::new(rest, &places, &fibres.growth),
                );
                let layer = if round > 0.0 {
                    Layer::new(&rest.form, kind, &points, round + fibres.tall * scale)?
                } else {
                    let size = f64::from(axes.determinant().abs().cbrt());
                    let full = full(rest, &pile, &points, &normals, size);
                    let tips = lifted(&pile, &points, &full, fibres.tall);
                    Layer::new(&pile.form, kind, &tips, 0.0)?
                };
                Some(Layer {
                    pile: Some(pile),
                    ..layer
                })
            }
        };
        Some(Posed {
            thing: self.clone(),
            axes: axes.as_dmat3(),
            normals,
            skin,
            tips,
            before: None,
        })
    }
}

impl Posed {
    /// The pose `seconds` after `before`, one of the same thing, so that its spots know how they move.
    #[must_use]
    pub fn after(self, before: &Self, seconds: f32) -> Self {
        let same = Arc::ptr_eq(&self.thing.rest, &before.thing.rest);
        let before = (same && seconds.is_finite() && seconds > 0.0).then(|| Before {
            skin: before.skin.clone(),
            axes: before.axes,
            seconds,
        });
        Self { before, ..self }
    }

    /// The thing this is a pose of.
    #[must_use]
    pub fn thing(&self) -> &Touchable {
        &self.thing
    }

    /// `spot` in this pose, on the skin and not on the tips of its fibres. `None` for one that is on no triangle of the thing.
    #[must_use]
    pub fn at(&self, spot: Spot) -> Option<SpotAt> {
        let number = usize::try_from(spot.triangle).ok()?;
        let triangle = self.thing.rest.slots.get(number).copied().flatten()?;
        let face = self.thing.rest.form.faces.get(triangle).copied()?;
        let part = |of: f64| {
            if of.is_finite() {
                of.clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        let [u, v] = spot.share.map(part);
        let share = [u, v.min(1.0 - u)];
        let out = if spot.out.is_finite() {
            spot.out
        } else {
            Vec3::ZERO
        };
        let on = On { triangle, share };
        let place = |skin: &Layer, axes: DMat3| {
            let at = skin.point(on);
            if skin.round <= 0.0 {
                return (at, DVec3::ZERO);
            }
            let out = self.carried(skin, axes, triangle) * out.as_dvec3();
            skin.out_at(at, out.normalize_or(DVec3::Y))
        };
        let (at, out) = place(&self.skin, self.axes);
        let faces = if self.skin.round > 0.0 {
            out.as_vec3()
        } else {
            let own = self.skin.faces(on).as_vec3();
            let normals = corners_of(&self.normals, face).map(Vec3::as_dvec3);
            unit(over(&normals, share).as_vec3(), own.normalize_or(Vec3::Y))
        };
        let moves = self.before.as_ref().map_or(Vec3::ZERO, |before| {
            let (was, _) = place(&before.skin, before.axes);
            (at - was).as_vec3() / before.seconds
        });
        Some(SpotAt {
            at: at.as_vec3(),
            faces,
            moves,
        })
    }

    /// The spot of the skin nearest to `point`, how a caller finds the places it names; `None` for a point that is no number.
    #[must_use]
    pub fn nearest(&self, point: Vec3) -> Option<Spot> {
        let point = point.is_finite().then_some(point.as_dvec3())?;
        let (body, mut open) = (self.skin.body(), Open::new());
        let (on, far) = body.nearest(point, 0.0, 0, &mut open)?;
        if far < f64::from(self.skin.round) || self.skin.holds(point) && self.skin.round > 0.0 {
            let place = self.skin.outside(point, DVec3::ZERO);
            return self.spot(place.on, place.out);
        }
        self.spot(on, point - self.skin.point(on))
    }

    pub(crate) fn off(&self, point: Vec3, most: f32) -> f32 {
        let (skin, p) = (&self.skin, point.as_dvec3());
        let far = f64::from(most) + f64::from(skin.round);
        let whole = skin.body().holds();
        let near = whole.is_some_and(|whole| off(&whole, p) < far * far);
        if !near {
            return most;
        }
        if skin.holds(p) {
            return 0.0;
        }
        let core = skin.body().off_sides(p, skin.off_core(p));
        let gap = core - f64::from(skin.round);
        narrow(gap.max(0.0)).min(most)
    }

    fn carried(&self, skin: &Layer, axes: DMat3, triangle: usize) -> DMat3 {
        let rest = &self.thing.rest;
        let face = rest.form.faces.get(triangle).copied().unwrap_or_default();
        let corner = |at: usize| rest.vertices.get(at).map(|one| Vec3::from(one.at));
        let still = face.map(|at| corner(at).unwrap_or_default().as_dvec3());
        let now = skin.triangles.get(triangle).copied().unwrap_or_default();
        carried(&still, &now, axes)
    }

    pub(super) fn spot(&self, on: On, way: DVec3) -> Option<Spot> {
        let out = if self.skin.round > 0.0 {
            let back = self.carried(&self.skin, self.axes, on.triangle).inverse();
            (back * way).normalize_or(DVec3::Y).as_vec3()
        } else {
            Vec3::ZERO
        };
        let triangle = self.thing.rest.numbers.get(on.triangle).copied()?;
        Some(Spot {
            triangle,
            share: on.share,
            out,
        })
    }

    pub(super) fn solid(&self) -> bool {
        self.skin.solid
    }

    pub(super) fn skin(&self) -> &Layer {
        &self.skin
    }

    pub(super) fn outside(&self) -> &Layer {
        self.tips.as_ref().unwrap_or(&self.skin)
    }

    pub(super) fn furred(&self) -> bool {
        self.tips.is_some()
    }
}
