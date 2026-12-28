/// Everything a frame may draw, kept once however often it is drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct World {
    pub meshes: Vec<Mesh>,
    pub strands: Vec<Strands>,
    pub surfaces: Vec<Surface>,
    pub pictures: Vec<Picture>,
}

/// One corner of a mesh.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corner {
    pub at: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub colour: [u8; 4],
}

/// A mesh's corners and the three of each of its faces, against the clock as seen from outside: the eye sees through a face from behind, as in `loom-render`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub corners: Vec<Corner>,
    pub indices: Vec<u32>,
}

/// Fibres that scatter light within them: `steps` + 1 points each, from the root up, `[x, y, z, half the thickness]`, one colour each, and the way the skin faces at the root of each, or none at all: a decal fades by it as on the skin, and without it lies on a fibre from every side.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Strands {
    pub steps: u32,
    pub points: Vec<[f32; 4]>,
    pub colours: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub look: StrandLook,
}

/// What a fibre's colour is multiplied by at its root, how much more at its tip, how rough it is along itself and around, what else its colour is multiplied by towards its tip, and how much brighter a decal is on it: a colour `c` becomes `c + lift c (1 - c)`, as light takes it on more than once among fibres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrandLook {
    pub root: f32,
    pub rise: f32,
    pub along: f32,
    pub around: f32,
    pub tip: [f32; 3],
    pub lift: f32,
}

impl Default for StrandLook {
    fn default() -> Self {
        Self {
            root: 1.0,
            rise: 0.1,
            along: 0.4,
            around: 0.42,
            tip: [1.0; 3],
            lift: 0.0,
        }
    }
}

/// An image that is laid on surfaces, where it repeats past its edges, and on decals, where it ends at them, row by row from the top left: rgb is a normal on a surface and a colour on a decal, alpha a shade.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    pub size: [u32; 2],
    pub texels: Vec<[u8; 4]>,
}

/// How a `Picture` lies on a surface: by the mesh's uv, or from three sides in the mesh's own space or in the world, so many times a metre.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Laid {
    #[default]
    Uv,
    Own(f32),
    World(f32),
}

/// What a surface is, beside its colour. `Sheer` is glass, a ghost, a ward: `opacity` of it is there, and `edge` more where it turns from the eye. `Puff` is a round soft spot on a square whose uv runs from -1 to 1, smoke or a spark: it covers what is behind it unless it only `adds` light, takes the light around it by `lit`, and fades within `soft` metres of what it touches. `Water` has waves and is seen from above; a corner's alpha says how shallow it is, from 0, deep, to 1, the shore, and the clearer it is, the more light the waves throw on its bed. `Falling` is a drop of rain or a `flake` of snow on such a square, with a light of its own, and is not there under a roof.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    #[default]
    Solid,
    Sheer {
        opacity: f32,
        edge: f32,
    },
    Puff {
        adds: f32,
        lit: f32,
        soft: f32,
    },
    Water {
        deep: [f32; 3],
        foam: [f32; 3],
        waves: f32,
        speed: f32,
        clarity: f32,
    },
    Falling {
        flake: bool,
    },
}

/// How a mesh takes light: its colour, how rough and how metal it is, how much a gloss it has beside its colour, a cloth's sheen, light of its own and what is laid on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    pub kind: Kind,
    pub colour: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    /// 1 for the gloss that glass, paint and skin have; 0 for a surface that is matte all through.
    pub gloss: f32,
    pub sheen: [f32; 3],
    /// How wide the sheen spreads.
    pub fuzz: f32,
    pub glow: [f32; 3],
    pub picture: Option<usize>,
    pub laid: Laid,
    /// How far the picture bends the light, 0 to 1.
    pub bump: f32,
}

impl Default for Surface {
    fn default() -> Self {
        Self {
            kind: Kind::Solid,
            colour: [1.0; 3],
            roughness: 1.0,
            metallic: 0.0,
            gloss: 1.0,
            sheen: [0.0; 3],
            fuzz: 0.5,
            glow: [0.0; 3],
            picture: None,
            laid: Laid::Uv,
            bump: 1.0,
        }
    }
}

/// What a `Thing` is: a mesh or fibres of the `World`, by their place in it, or a mesh whose corners were moved one by one. `Posed` has the place and the normal of each corner in the world, all of the first copy's before the next's; `Grown` are fibres that are there for one moment, as on skin that bends.
#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    Mesh(usize),
    Posed(usize, Vec<[f32; 6]>),
    Strands(usize),
    Grown(Strands),
}

impl Default for Body {
    fn default() -> Self {
        Self::Mesh(0)
    }
}

/// One copy of a body: the three rows of where it stands, and the colour it is multiplied by.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Copied {
    pub place: [[f32; 4]; 3],
    pub tint: [f32; 4],
}

/// Copies of one body in one material, by its place in the `World`; fibres have a look of their own and need none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thing {
    pub body: Body,
    pub surface: usize,
    pub copies: Vec<Copied>,
    /// Whether it keeps the lights from what lies behind it.
    pub casts: bool,
}

/// The camera: where it stands, its three ways, how tall its view is, what is sharp in it and between which distances it sees at all.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    pub at: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub ahead: [f32; 3],
    /// Half of what the picture shows from its foot to its top, in metres, a metre ahead or, if `parallel`, at any distance.
    pub tall: f32,
    /// Whether all it sees comes along one way, so that a thing is as large however far off it is.
    pub parallel: bool,
    /// The radius of the opening, in metres: 0 has everything sharp.
    pub opening: f32,
    /// How far ahead things are sharp, in metres.
    pub focus: f32,
    /// How far ahead the nearest thing that it sees may be and how far the last, in metres, as flat planes across the view; below 0 is behind it, for a `parallel` one alone. What it does not see still throws shadows and shows in a gloss.
    pub near: f32,
    pub far: f32,
}

pub(crate) const FARTHEST: f32 = 1e6;

impl Default for Lens {
    fn default() -> Self {
        Self {
            at: [0.0; 3],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            ahead: [0.0, 0.0, -1.0],
            tall: 0.0,
            parallel: false,
            opening: 0.0,
            focus: 1.0,
            near: 0.0,
            far: FARTHEST,
        }
    }
}

/// A ball that gives light and is never seen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ball {
    pub at: [f32; 3],
    pub radius: f32,
    pub light: [f32; 3],
}

/// Light from all around: the same everywhere, a glow about one way and what the floor throws back.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dome {
    pub all: [f32; 3],
    pub glow: [f32; 3],
    pub glow_towards: [f32; 3],
    pub glow_power: f32,
    pub floor: [f32; 3],
}

/// A far window with bars that gives light and shows in a gloss: the way to it, half its width as a tangent, and its light.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pane {
    pub towards: [f32; 3],
    pub half: f32,
    pub light: [f32; 3],
}

/// Sun that falls through a window with bars: the way to the sun, its light, the middle of the window, its two half sides and how soft its edge is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Beam {
    pub towards: [f32; 3],
    pub light: [f32; 3],
    pub at: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub soft: f32,
}

/// The sun or the moon: the way to it, its light on a face that looks at it, and how wide it is from its middle to its rim, in radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sun {
    pub towards: [f32; 3],
    pub light: [f32; 3],
    pub half: f32,
}

/// A lamp that fades to nothing at `reach`, as `loom-render` has it: its shadows are as soft as its ball is wide.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lamp {
    pub at: [f32; 3],
    pub radius: f32,
    pub light: [f32; 3],
    pub reach: f32,
    /// Whether things keep its light from what lies behind them.
    pub casts: bool,
    /// How near it nothing throws a shadow, in metres, so that a lamp's own glass can hold it.
    pub clear: f32,
}

/// Haze between the eye and what it sees: how thick, how far off it begins, how it thins with height, and its colour.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Haze {
    pub density: f32,
    pub start: f32,
    pub falloff: f32,
    pub colour: [f32; 3],
    /// How much of the sun is in it where the eye looks towards the sun.
    pub sun: f32,
}

/// What the weather did to all that is solid and open to the sky, each from 0 to 1: rings of rain on water and in puddles, how wet the ground is, and how much snow lies.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weather {
    pub rain: f32,
    pub wet: f32,
    pub lying: f32,
}

/// Sunlight seen in the air: the share of it that a metre of air scatters, and how far from the eye.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shafts {
    pub density: f32,
    pub reach: f32,
}

/// What is seen behind everything and in a gloss: the whole sky from up to down, once around from +x through +z.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sky {
    pub size: [u32; 2],
    pub texels: Vec<[f32; 3]>,
}

/// A picture thrown on the solid things, the water and the fibres that lie in a unit cube, along the cube's y.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Decal {
    pub place: [[f32; 4]; 3],
    /// The way back from the world into the cube.
    pub inverse: [[f32; 4]; 3],
    pub colour: [f32; 4],
    pub soft: f32,
    pub picture: Option<usize>,
}

/// The lights a frame is drawn in, and the air and the marks on what they fall on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Studio {
    pub dome: Dome,
    pub balls: Vec<Ball>,
    pub pane: Option<Pane>,
    pub beam: Option<Beam>,
    pub sun: Option<Sun>,
    pub lamps: Vec<Lamp>,
    pub haze: Haze,
    pub shafts: Shafts,
    pub weather: Weather,
    /// How fast the wind blows, in metres a second: it makes water rough.
    pub wind: f32,
    /// Without one the eye sees the dome.
    pub sky: Option<Sky>,
    pub decals: Vec<Decal>,
    /// The clock that waves run by, in seconds.
    pub time: f32,
}

/// The world at one time within a frame's open shutter.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moment {
    pub lens: Lens,
    pub studio: Studio,
    pub things: Vec<Thing>,
}

/// One frame to draw: its size in pixels, the most ways of light a pixel, its number in the film, by which its chances fall, and the moments of its open shutter in order, each for as many of the samples; fewer samples than moments are spread evenly about the middle.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub size: [u32; 2],
    pub samples: u32,
    /// How much grain a pixel may keep: its likely error, of its colours, its parts and its cover, as a share of the light about it, in the dark of a light between that and the picture's mean. A pixel under it takes no more samples; at 0 each takes them all.
    pub grain: f32,
    pub number: u32,
    pub moments: Vec<Moment>,
}
