use crate::{
    bound::Bound,
    shape::{
        Mesh,
        basic::{block, corner, ring, round, sphere},
        carve, hull, wild,
    },
    surface::{self, Surface},
};
use glam::Vec2;
use loom_render::{Gpu, Instance, Mat4, MaterialId, MeshId, Scene, Vec3, Wind};
use std::collections::BTreeMap;

/// A stock shape about one unit across, to be scaled when it is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shape {
    Block,
    Ball,
    Fluff,
    Post,
    Corner,
    Cone,
    Ring,
    Masonry,
    Mossy,
    Boulder,
    Rock,
    Pebble,
    Moss,
    Trunk,
    Flame,
    Barrel,
    Hull,
    Tent,
    Pine,
    FarPine,
    HillPine,
    Grass,
    Fern,
    Shrub,
    Blossom,
    Litter,
    Flower,
    Reed,
}

pub(crate) fn paint(rgb: u32) -> [f32; 4] {
    let [_, red, green, blue] = rgb.to_be_bytes();
    let linear = |value| {
        let share = f32::from(value) / 255.;
        if share <= 0.04045 {
            share / 12.92
        } else {
            ((share + 0.055) / 1.055).powf(2.4)
        }
    };
    [linear(red), linear(green), linear(blue), 1.]
}

/// A place moved by so much.
#[must_use]
pub fn tr(x: f32, y: f32, z: f32) -> Mat4 {
    Mat4::from_translation(Vec3::new(x, y, z))
}

pub(crate) const SHAPES: [(Shape, fn() -> Mesh); 28] = [
    (Shape::Block, block),
    (Shape::Ball, || sphere(22, 14, 0.)),
    (Shape::Fluff, || sphere(34, 22, 0.022)),
    (Shape::Post, || round(0.5)),
    (Shape::Corner, corner),
    (Shape::Cone, || round(0.04)),
    (Shape::Ring, ring),
    (Shape::Masonry, || carve::block(0.)),
    (Shape::Mossy, || carve::block(1.)),
    (Shape::Boulder, || carve::rock(34, 22, 1, 0.86)),
    (Shape::Rock, || carve::rock(20, 13, 3, 0.86)),
    (Shape::Pebble, || carve::rock(11, 7, 2, 0.)),
    (Shape::Moss, carve::moss),
    (Shape::Trunk, carve::trunk),
    (Shape::Flame, carve::flame),
    (Shape::Barrel, carve::barrel),
    (Shape::Hull, hull::hull),
    (Shape::Tent, carve::tent),
    (Shape::Pine, || wild::pine(20, 9)),
    (Shape::FarPine, || wild::pine(10, 5)),
    (Shape::HillPine, || wild::pine(7, 3)),
    (Shape::Grass, wild::grass),
    (Shape::Fern, wild::fern),
    (Shape::Shrub, wild::shrub),
    (Shape::Blossom, wild::blossom),
    (Shape::Litter, wild::litter),
    (Shape::Flower, wild::flower),
    (Shape::Reed, wild::reed),
];

impl Shape {
    fn mesh(self) -> Mesh {
        let own = SHAPES.iter().find(|(shape, _)| *shape == self);
        own.map_or_else(Mesh::default, |(_, build)| build())
    }
}

const STILL: Wind = Wind {
    along: Vec2::X,
    speed: 0.,
    gusts: 0.,
};

type Batches = BTreeMap<(Surface, Shape), Vec<Instance>>;

/// Gathers shapes by what they are made of, and draws each kind in one go.
#[derive(Debug)]
pub struct Brushes {
    meshes: BTreeMap<Shape, MeshId>,
    surfaces: BTreeMap<Surface, MaterialId>,
    bounds: BTreeMap<Shape, Bound>,
    batches: Batches,
    light: Batches,
    shade: bool,
    shallow: f32,
    blown: f32,
    breeze: f32,
    wind: Wind,
}

/// Shapes put down once, to be drawn again and again.
#[derive(Default)]
pub struct Stencil(Vec<Print>);

struct Print {
    key: (Surface, Shape),
    bound: Bound,
    casts: bool,
    all: Vec<Instance>,
}

impl Brushes {
    /// Brushes without a mesh or a surface: what is drawn with them can be told, but not seen.
    #[must_use]
    pub const fn dry() -> Self {
        Self {
            meshes: BTreeMap::new(),
            surfaces: BTreeMap::new(),
            bounds: BTreeMap::new(),
            batches: BTreeMap::new(),
            light: BTreeMap::new(),
            shade: true,
            shallow: 0.,
            blown: 0.,
            breeze: 1.,
            wind: STILL,
        }
    }
    /// Brushes with every shape and surface uploaded.
    pub fn new(gpu: &mut Gpu) -> Self {
        let mut all = Self {
            surfaces: surface::palette(gpu).into_iter().collect(),
            ..Self::dry()
        };
        for (shape, build) in SHAPES {
            let (vertices, indices) = build();
            all.bounds.insert(shape, Bound::of(&vertices));
            all.meshes.insert(shape, gpu.mesh(&vertices, &indices));
        }
        all
    }
    /// Starts a picture in which the wind has blown for so many seconds, and bends what grows so much more than a light one.
    pub fn begin(&mut self, blown: f32, breeze: f32) {
        (self.blown, self.breeze) = (blown, breeze);
    }
    /// The wind the scene is given, which pushes what grows further than its own swing: `stamp` leaves room for it.
    pub const fn wind(&mut self, wind: Wind) {
        self.wind = wind;
    }
    /// Whether what comes next throws a shadow.
    pub const fn shade(&mut self, throws: bool) {
        self.shade = throws;
    }
    /// How shallow the `Surface::Water` that comes next is: 0 for open water, as it is from the start, and 1 for the foam of a shore.
    pub const fn shallow(&mut self, share: f32) {
        self.shallow = share;
    }

    fn list(&mut self, key: (Surface, Shape)) -> &mut Vec<Instance> {
        let lists = if self.shade {
            &mut self.batches
        } else {
            &mut self.light
        };
        lists.entry(key).or_default()
    }

    #[cfg(test)]
    pub(crate) fn placed(&self) -> Vec<Mat4> {
        let all = self.batches.values().flatten();
        all.map(|one| one.place).collect()
    }

    /// Puts a shape down, `size` large, in an sRGB colour written `0x00RR_GGBB`. Water has its own colours, and takes only what `shallow` says.
    pub fn put(&mut self, surface: Surface, shape: Shape, at: Mat4, size: [f32; 3], rgb: u32) {
        let mut tint = paint(rgb);
        if surface == Surface::Water {
            tint[3] = self.shallow;
        }
        let place = at * Mat4::from_scale(size.into());
        self.list((surface, shape)).push(Instance::new(place, tint));
    }
    /// Puts down a shape that bends in the wind by up to `sway`.
    pub fn grow(&mut self, shape: Shape, at: Mat4, size: [f32; 3], rgb: u32, sway: f32) {
        let gust = at.w_axis.x * 0.7 + at.w_axis.z * 0.45;
        let place = at * Mat4::from_scale(size.into());
        let wobble = self.blown * 1.7 + gust;
        let sway = sway * self.breeze;
        self.list((Surface::Leaf, shape)).push(Instance {
            wobble,
            sway,
            ..Instance::new(place, paint(rgb))
        });
    }
    /// A block with soft edges.
    pub fn block(&mut self, of: Surface, at: Mat4, size: [f32; 3], rgb: u32) {
        self.put(of, Shape::Block, at, size, rgb);
    }
    /// A smooth ball.
    pub fn ball(&mut self, of: Surface, at: Mat4, size: [f32; 3], rgb: u32) {
        self.put(of, Shape::Ball, at, size, rgb);
    }
    /// An upright round post.
    pub fn post(&mut self, of: Surface, at: Mat4, size: [f32; 3], rgb: u32) {
        self.put(of, Shape::Post, at, size, rgb);
    }
    /// An upright cone.
    pub fn cone(&mut self, of: Surface, at: Mat4, size: [f32; 3], rgb: u32) {
        self.put(of, Shape::Cone, at, size, rgb);
    }
    /// A flat ring that marks the ground.
    pub fn ring(&mut self, at: Mat4, size: f32, rgb: u32) {
        self.put(Surface::Mark, Shape::Ring, at, [size, 1., size], rgb);
    }
    fn bound(&mut self, shape: Shape) -> Bound {
        let bound = self.bounds.entry(shape);
        *bound.or_insert_with(|| Bound::of(&shape.mesh().0))
    }
    /// Keeps what `draw` puts down, as it is in still air, to be stamped in any wind. What `draw` sets for wind, shadow and water ends with it.
    pub fn stencil(&mut self, draw: impl FnOnce(&mut Self)) -> Stencil {
        let (blown, breeze, wind) = (self.blown, self.breeze, self.wind);
        let (shade, shallow) = (self.shade, self.shallow);
        let batches = std::mem::take(&mut self.batches);
        let light = std::mem::take(&mut self.light);
        self.begin(0., 1.);
        draw(self);
        self.begin(blown, breeze);
        (self.wind, self.shade, self.shallow) = (wind, shade, shallow);
        let casts = std::mem::replace(&mut self.batches, batches).into_iter();
        let light = std::mem::replace(&mut self.light, light).into_iter();
        let all = casts
            .map(|batch| (batch, true))
            .chain(light.map(|batch| (batch, false)));
        let prints = all.map(|((key, all), casts)| Print {
            key,
            bound: self.bound(key.1),
            casts,
            all,
        });
        Stencil(prints.collect())
    }
    /// Draws those of a stencil that `keep` lets through by place and by how far from it they reach, swayed and blown; past `shade` metres from `from` they throw no shadow.
    pub fn stamp(
        &mut self,
        stencil: &Stencil,
        (from, shade): (Vec3, f32),
        keep: impl Fn(Vec3, f32) -> bool,
    ) {
        let (time, breeze, wind) = (self.blown * 1.7, self.breeze, self.wind);
        for print in &stencil.0 {
            let blades = matches!(print.key.1, Shape::Grass | Shape::Litter | Shape::Flower);
            let casts = self.batches.entry(print.key).or_default();
            let light = self.light.entry(print.key).or_default();
            for one in &print.all {
                let one = Instance {
                    wobble: one.wobble + time,
                    sway: one.sway * breeze,
                    ..*one
                };
                let at = one.place.w_axis.truncate();
                if !keep(at, print.bound.reach(&one, wind)) {
                    continue;
                }
                let far = at.distance(from) > shade;
                let list = if !print.casts || blades || far {
                    &mut *light
                } else {
                    &mut *casts
                };
                list.push(one);
            }
        }
    }
    /// The material of a surface, for a mesh of the caller's own.
    #[must_use]
    pub fn material(&self, surface: Surface) -> Option<MaterialId> {
        self.surfaces.get(&surface).copied()
    }
    /// Hands all that was put down to `scene`, and starts anew.
    pub fn flush(&mut self, scene: &mut Scene) {
        let light = self
            .light
            .iter_mut()
            .map(|(key, batch)| (key, batch, false));
        let casts = self
            .batches
            .iter_mut()
            .map(|(key, batch)| (key, batch, true));
        for ((surface, shape), batch, casts) in casts.chain(light) {
            if let (Some(&mesh), Some(&material), false) = (
                self.meshes.get(shape),
                self.surfaces.get(surface),
                batch.is_empty(),
            ) {
                if casts {
                    scene.draw(mesh, material, batch);
                } else {
                    scene.draw_shadowless(mesh, material, batch);
                }
            }
            batch.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDS: [[f32; 2]; 4] = [[0., 1.], [3., 1.], [40., 1.6], [90., 2.5]];

    fn brushes([blown, breeze]: [f32; 2]) -> Brushes {
        Brushes {
            blown,
            breeze,
            ..Brushes::dry()
        }
    }

    fn meadow(b: &mut Brushes) {
        for (x, shape) in [(1., Shape::Grass), (2., Shape::Shrub), (3., Shape::Reed)] {
            b.grow(shape, tr(x, 0., x), [1.; 3], 0x0066_9944, 0.06);
        }
    }

    fn bent(b: &Brushes) -> Vec<[f32; 2]> {
        let all = b.batches.values().chain(b.light.values()).flatten();
        let mut all: Vec<_> = all.map(|one| [one.wobble, one.sway]).collect();
        all.sort_by(|a, b| a[0].total_cmp(&b[0]));
        all
    }

    #[test]
    fn a_stencil_bends_the_same_whatever_wind_it_was_made_in() {
        for now in WINDS {
            let mut fresh = brushes(now);
            meadow(&mut fresh);
            let fresh = bent(&fresh);
            assert_eq!(fresh.len(), 3);
            for made in WINDS {
                let mut b = brushes(made);
                let stencil = b.stencil(meadow);
                assert_eq!([b.blown, b.breeze], made, "the wind blows on");
                assert!(bent(&b).is_empty(), "nothing is left lying");
                b.begin(now[0], now[1]);
                b.stamp(&stencil, (Vec3::ZERO, f32::MAX), |_, _| true);
                let stamped = bent(&b);
                assert_eq!(stamped.len(), fresh.len());
                for (one, other) in stamped.iter().flatten().zip(fresh.iter().flatten()) {
                    assert!((one - other).abs() < 1e-4, "{made:?}: {one}, not {other}");
                }
            }
        }
    }

    #[test]
    fn a_stencil_keeps_what_throws_no_shadow_and_the_callers_own_setting() {
        let mut b = Brushes::dry();
        for own in [true, false] {
            b.shade(own);
            let stencil = b.stencil(|b| {
                b.shade(true);
                b.block(Surface::Wood, tr(1., 0., 0.), [1.; 3], 0);
                b.shade(false);
                b.block(Surface::Wood, tr(2., 0., 0.), [1.; 3], 0);
                b.ball(Surface::Glow, tr(3., 0., 0.), [1.; 3], 0);
                b.shade(!own);
            });
            assert_eq!(b.shade, own);
            assert!(b.batches.is_empty() && b.light.is_empty());
            for _ in 0..2 {
                b.stamp(&stencil, (Vec3::ZERO, f32::MAX), |_, _| true);
                let places = |all: &Batches| -> Vec<f32> {
                    all.values()
                        .flatten()
                        .map(|one| one.place.w_axis.x)
                        .collect()
                };
                assert_eq!(places(&b.batches), [1.]);
                assert_eq!(places(&b.light), [2., 3.]);
                (b.batches, b.light) = Default::default();
            }
        }
    }

    #[test]
    fn water_is_open_until_it_is_said_to_be_shallow() {
        let alphas = |b: &Brushes| -> Vec<f32> {
            let all = b.batches.values().chain(b.light.values()).flatten();
            all.map(|one| one.tint[3]).collect()
        };
        for (shape, build) in SHAPES {
            assert!(build().0.iter().all(|one| one.colour[3] == 255));
            let mut b = Brushes::dry();
            let put = |b: &mut Brushes, of| b.put(of, shape, tr(0., 0., 0.), [1.; 3], 0x00ff_ffff);
            put(&mut b, Surface::Water);
            b.shallow(0.4);
            put(&mut b, Surface::Water);
            put(&mut b, Surface::Stone);
            let stencil = b.stencil(|b| {
                put(b, Surface::Water);
                b.shallow(1.);
                put(b, Surface::Water);
            });
            put(&mut b, Surface::Water);
            assert_eq!(alphas(&b), [1., 0., 0.4, 0.4], "{shape:?}");
            b.batches.clear();
            b.stamp(&stencil, (Vec3::ZERO, f32::MAX), |_, _| true);
            assert_eq!(alphas(&b), [0.4, 1.], "{shape:?}");
        }
    }

    fn reach(b: &mut Brushes, draw: impl FnOnce(&mut Brushes)) -> f32 {
        let stencil = b.stencil(draw);
        let reach = std::cell::Cell::new(0.);
        b.stamp(&stencil, (Vec3::ZERO, 0.), |_, far| {
            reach.set(far);
            true
        });
        reach.get()
    }

    #[test]
    fn no_shape_reaches_out_of_what_a_stamp_tells() {
        let turned = tr(4., 1., -3.) * Mat4::from_rotation_x(0.7) * Mat4::from_rotation_z(0.4);
        let slanted = Mat4::from_scale(Vec3::new(3., 1., 0.5)) * turned;
        let size = [0.6, 1.8, 1.1];
        let mut b = brushes([3., 2.]);
        for (shape, build) in SHAPES {
            for (at, sway) in [turned, slanted].into_iter().zip([0., 0.3]) {
                let told = reach(&mut b, |b| b.grow(shape, at, size, 0, sway));
                let place = at * Mat4::from_scale(size.into());
                let furthest = build().0.into_iter().flat_map(|one| {
                    let [x, y, z] = one.at;
                    let lean = sway * 2. * y.max(0.).powi(2);
                    [-lean, lean].map(|lean| Vec3::new(x + lean, y, z))
                });
                let furthest = furthest.map(|at| place.transform_vector3(at).length());
                let furthest = furthest.fold(0., f32::max);
                assert!(told >= furthest * 0.9999, "{shape:?}: {told} < {furthest}");
                assert!(told < furthest * 2.5, "{shape:?}: {told} for {furthest}");
            }
        }
    }

    #[test]
    fn a_stamp_leaves_room_for_the_scenes_wind() {
        let mut b = Brushes::dry();
        let mut told = |speed, sway| {
            b.wind(Wind { speed, ..STILL });
            reach(&mut b, |b| {
                b.grow(Shape::Reed, tr(0., 0., 0.), [1.; 3], 0, sway);
            })
        };
        let still = told(0., 0.1);
        assert!(told(8., 0.1) > still + 0.4, "{still}");
        assert!((told(8., 0.) - told(0., 0.)).abs() < 1e-6);
    }

    #[test]
    fn a_tent_at_the_edge_of_the_view_is_stamped() {
        let eye = loom_render::Eye {
            view: Mat4::IDENTITY,
            proj: Mat4::from_translation(Vec3::Z * 0.5) * Mat4::from_scale(Vec3::new(1., 1., 0.1)),
        };
        let mut b = Brushes::dry();
        let stencil = b.stencil(|b| {
            b.put(Surface::Cloth, Shape::Tent, tr(0., -2.4, 0.), [1.; 3], 0);
        });
        b.stamp(&stencil, (Vec3::ZERO, f32::MAX), |at, reach| {
            eye.sees(at, reach)
        });
        assert_eq!(b.placed().len(), 1, "its ridge rises into view");
    }

    #[test]
    fn a_colour_is_made_linear_as_srgb_says() {
        let expected = [0.003_035_3, 0.215_860_5, 1., 1.];
        for (one, other) in paint(0x000a_80ff).into_iter().zip(expected) {
            assert!((one - other).abs() < 1e-6, "{one}, not {other}");
        }
        assert_eq!(paint(0), [0., 0., 0., 1.]);
    }
}
