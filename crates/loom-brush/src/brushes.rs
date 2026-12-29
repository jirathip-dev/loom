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
mod tests;
