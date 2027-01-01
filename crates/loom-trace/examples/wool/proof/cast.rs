use loom_audio::{Material, materials};
use loom_physics::{Cloth, Shape, Vec2, Vec3};
use loom_render::{Coat, Fibres};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Lump {
    pub from: Vec3,
    pub to: Vec3,
    pub radius: f32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Cut {
    pub at: Vec3,
    pub wide: f32,
    pub thick: f32,
}

#[derive(Clone, Debug)]
pub(crate) struct Strip {
    pub cuts: Vec<Cut>,
    /// How far its edges stand up from its middle, as a share of its width.
    pub cup: f32,
    pub firmness: f32,
    pub density: f32,
    pub paint: [u8; 3],
    pub fibres: Option<Fibres>,
}

#[derive(Clone, Debug)]
pub(crate) struct Toy {
    pub trunk: Vec<Lump>,
    pub head: Lump,
    pub on_head: Vec<Lump>,
    pub arm: Lump,
    pub neck: f32,
    pub blend: f32,
    pub grain: f32,
    pub firmness: f32,
    pub paint: [u8; 3],
    pub pale: [u8; 3],
    pub fibres: Fibres,
    pub sounds: Material<'static>,
    pub ear: Option<Strip>,
    pub eye: Eye,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Eye {
    pub radius: f32,
    pub out: f32,
    pub up: f32,
    pub mouth: f32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Hard {
    pub shape: Shape,
    pub density: f32,
    pub at: Vec2,
    pub speed: f32,
    pub colour: [f32; 3],
    pub sounds: Material<'static>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sheet {
    pub half: Vec2,
    pub on: Vec3,
    pub high: f32,
    /// How far any of it may fall, hang or slip from there.
    pub gives: f32,
    pub turn: f32,
    pub of: Cloth,
    pub paint: [[u8; 3]; 2],
}

#[derive(Clone, Debug)]
pub(crate) struct Cast {
    pub toys: [Toy; 2],
    pub apart: f32,
    /// How high the picture is where they sit, in metres.
    pub tall: f32,
    pub hard: Hard,
    pub leaf: Strip,
    pub sheet: Sheet,
}

const fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

const fn ball(at: Vec3, radius: f32) -> Lump {
    Lump {
        from: at,
        to: at,
        radius,
    }
}

const fn long(from: Vec3, to: Vec3, radius: f32) -> Lump {
    Lump { from, to, radius }
}

impl Lump {
    pub(crate) fn mirrored(self) -> Self {
        let flip = v(-1.0, 1.0, 1.0);
        Self {
            from: self.from * flip,
            to: self.to * flip,
            ..self
        }
    }

    pub(crate) fn off(self, at: Vec3) -> f32 {
        let along = self.to - self.from;
        let far = (at - self.from).dot(along) / along.length_squared().max(f32::MIN_POSITIVE);
        at.distance(self.from + along * far.clamp(0.0, 1.0)) - self.radius
    }

    pub(crate) fn middle(self) -> Vec3 {
        (self.from + self.to) * 0.5
    }

    fn grown(self, by: f32) -> Self {
        Self {
            from: self.from * by,
            to: self.to * by,
            radius: self.radius * by,
        }
    }
}

impl Toy {
    pub(crate) fn lumps(&self) -> impl Iterator<Item = Lump> {
        let both = |own: &Lump| [*own, own.mirrored()];
        let sides = self.trunk.iter().chain(&self.on_head).flat_map(both);
        sides
            .chain([self.head, self.arm, self.arm.mirrored()])
            .collect::<Vec<_>>()
            .into_iter()
    }

    fn grown(self, by: f32) -> Self {
        let all = |own: Vec<Lump>| own.into_iter().map(|one| one.grown(by)).collect();
        let ear = self.ear.map(|ear| Strip {
            cuts: ear.cuts.into_iter().map(|cut| cut.grown(by)).collect(),
            ..ear
        });
        Self {
            trunk: all(self.trunk),
            head: self.head.grown(by),
            on_head: all(self.on_head),
            arm: self.arm.grown(by),
            neck: self.neck * by,
            blend: self.blend * by,
            ear,
            eye: Eye {
                radius: self.eye.radius * by,
                ..self.eye
            },
            ..self
        }
    }
}

impl Cut {
    fn grown(self, by: f32) -> Self {
        Self {
            at: self.at * by,
            wide: self.wide * by,
            thick: self.thick * by,
        }
    }
}

fn cut(at: Vec3, wide: f32, thick: f32) -> Cut {
    Cut { at, wide, thick }
}

fn wool() -> Fibres {
    let own = Fibres::wool();
    Fibres {
        coat: Coat {
            length: 0.0125,
            width: 0.0012,
            wool: 0.0046,
            density: 420_000.0,
            ..own.coat
        },
        ..own
    }
}

fn fur() -> Fibres {
    Fibres {
        clump: 0.3,
        tuft: 0.007,
        mottle: 0.12,
        strays: 0.02,
        tip: [1.3, 1.25, 1.15],
        ..Fibres::from(Coat {
            length: 0.0085,
            width: 0.0007,
            curl: 0.4,
            lean: 0.72,
            density: 620_000.0,
            ..Coat::default()
        })
    }
}

pub(crate) fn nap() -> Fibres {
    Fibres {
        loose: 0.12,
        under: 0.5,
        short: 0.4,
        ..Fibres::from(Coat {
            length: 0.0022,
            width: 0.0005,
            curl: 1.0,
            lean: 0.9,
            density: 600_000.0,
            ..Coat::default()
        })
    }
}

pub(crate) fn moss() -> Fibres {
    Fibres {
        clump: 0.6,
        tuft: 0.011,
        mottle: 0.7,
        strays: 0.05,
        under: 0.35,
        short: 0.55,
        tip: [1.7, 1.55, 0.9],
        rises: 40.0,
        ..Fibres::from(Coat {
            length: 0.0115,
            width: 0.0016,
            curl: 0.95,
            lean: 0.45,
            density: 230_000.0,
            ..Coat::default()
        })
    }
}

fn squat(paint: [u8; 3], pale: [u8; 3]) -> Toy {
    Toy {
        trunk: vec![
            ball(v(0.0, 0.074, 0.0), 0.078),
            long(v(0.045, 0.028, 0.035), v(0.058, 0.03, 0.085), 0.027),
        ],
        head: ball(v(0.0, 0.196, 0.01), 0.068),
        on_head: vec![
            ball(v(0.049, 0.25, 0.0), 0.024),
            ball(v(0.0, 0.176, 0.056), 0.03),
        ],
        arm: long(v(0.06, 0.122, 0.018), v(0.124, 0.108, 0.046), 0.022),
        neck: 0.138,
        blend: 0.016,
        grain: 0.032,
        firmness: 9000.0,
        paint,
        pale,
        fibres: wool(),
        sounds: materials::WOOL,
        ear: None,
        eye: Eye {
            radius: 0.0125,
            out: 0.46,
            up: 0.2,
            mouth: -0.42,
        },
    }
}

fn lanky(paint: [u8; 3], pale: [u8; 3]) -> Toy {
    Toy {
        trunk: vec![
            long(v(0.0, 0.056, 0.0), v(0.0, 0.155, 0.0), 0.05),
            long(v(0.03, 0.026, 0.03), v(0.048, 0.024, 0.15), 0.021),
        ],
        head: long(v(0.0, 0.25, 0.004), v(0.0, 0.276, 0.0), 0.045),
        on_head: vec![long(v(0.0, 0.25, 0.034), v(0.0, 0.246, 0.056), 0.022)],
        arm: long(v(0.044, 0.168, 0.012), v(0.12, 0.146, 0.044), 0.0165),
        neck: 0.208,
        blend: 0.014,
        grain: 0.028,
        firmness: 14_000.0,
        paint,
        pale,
        fibres: fur(),
        sounds: materials::PLUSH,
        ear: Some(Strip {
            cuts: vec![
                cut(v(0.02, 0.306, -0.006), 0.024, 0.007),
                cut(v(0.026, 0.338, -0.013), 0.036, 0.0065),
                cut(v(0.033, 0.37, -0.016), 0.042, 0.006),
                cut(v(0.04, 0.4, -0.011), 0.04, 0.0055),
                cut(v(0.046, 0.421, 0.006), 0.032, 0.005),
                cut(v(0.05, 0.427, 0.028), 0.012, 0.005),
            ],
            cup: 0.035,
            firmness: 1.5e6,
            density: 90.0,
            paint,
            fibres: Some(fur()),
        }),
        eye: Eye {
            radius: 0.0095,
            out: 0.52,
            up: 0.24,
            mouth: -0.36,
        },
    }
}

pub(crate) fn round() -> Cast {
    Cast {
        toys: [
            squat([196, 92, 50], [236, 196, 150]),
            squat([112, 126, 142], [214, 214, 206]).grown(0.88),
        ],
        apart: 0.114,
        tall: 0.37,
        hard: Hard {
            shape: Shape::Ball { radius: 0.043 },
            density: 1400.0,
            at: Vec2::new(0.44, 0.035),
            speed: 0.8,
            colour: [0.36, 0.035, 0.03],
            sounds: materials::STONE,
        },
        leaf: Strip {
            cuts: vec![
                cut(v(0.0, -0.03, 0.0), 0.005, 0.0034),
                cut(v(0.0, 0.0, 0.0), 0.005, 0.0032),
                cut(v(-0.002, 0.03, -0.002), 0.006, 0.0026),
                cut(v(-0.006, 0.06, -0.006), 0.04, 0.0016),
                cut(v(-0.012, 0.092, -0.008), 0.074, 0.0013),
                cut(v(-0.02, 0.124, -0.002), 0.08, 0.0012),
                cut(v(-0.028, 0.152, 0.014), 0.056, 0.0011),
                cut(v(-0.034, 0.17, 0.038), 0.008, 0.001),
            ],
            cup: 0.12,
            firmness: 1.5e8,
            density: 250.0,
            paint: [104, 142, 48],
            fibres: None,
        },
        sheet: Sheet {
            half: Vec2::splat(0.08),
            on: v(0.0, 0.234, -0.035),
            high: 0.016,
            gives: 0.085,
            turn: 0.1,
            of: Cloth {
                thick: 0.0024,
                weight: 0.9,
                bend: 2e-5,
                grain: 0.02,
            },
            paint: [[226, 206, 160], [160, 48, 44]],
        },
    }
}

pub(crate) fn long_limbed() -> Cast {
    Cast {
        toys: [
            lanky([150, 116, 86], [224, 206, 182]),
            lanky([92, 80, 104], [206, 196, 208]).grown(0.93),
        ],
        apart: 0.104,
        tall: 0.45,
        hard: Hard {
            shape: Shape::Drum {
                half: 0.03,
                radius: 0.036,
            },
            density: 700.0,
            at: Vec2::new(0.42, 0.05),
            speed: 0.8,
            colour: [0.3, 0.13, 0.05],
            sounds: materials::WOOD,
        },
        leaf: Strip {
            cuts: vec![
                cut(v(0.0, -0.03, 0.0), 0.005, 0.003),
                cut(v(0.0, 0.0, 0.0), 0.006, 0.0028),
                cut(v(-0.004, 0.05, -0.006), 0.016, 0.0018),
                cut(v(-0.012, 0.1, -0.012), 0.024, 0.0014),
                cut(v(-0.022, 0.15, -0.01), 0.026, 0.0012),
                cut(v(-0.034, 0.195, 0.008), 0.02, 0.0011),
                cut(v(-0.044, 0.225, 0.042), 0.004, 0.001),
            ],
            cup: 0.12,
            firmness: 7e8,
            density: 250.0,
            paint: [92, 128, 66],
            fibres: None,
        },
        sheet: Sheet {
            half: Vec2::new(0.095, 0.055),
            on: v(0.0, 0.045, 0.112),
            high: 0.012,
            gives: 0.06,
            turn: 0.1,
            of: Cloth {
                thick: 0.0022,
                weight: 0.7,
                bend: 1e-5,
                grain: 0.02,
            },
            paint: [[70, 110, 128], [230, 224, 204]],
        },
    }
}
