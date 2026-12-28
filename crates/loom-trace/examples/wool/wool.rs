use std::f32::consts::TAU;

use loom_streams::{Seed, Stream, StreamName, Streams};

use crate::number::{byte, real, whole};
use crate::vector::{V, add, cross, dot, mul, sub, unit};

pub(crate) const SEGMENTS: u32 = 14;
pub(crate) const POINTS: usize = 15;
const THREADS: usize = 6;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Wool {
    pub(crate) length: f32,
    pub(crate) short_coat: f32,
    pub(crate) width: f32,
    pub(crate) curl: f32,
    pub(crate) rise: f32,
    pub(crate) clump: f32,
    pub(crate) tuft: f32,
    pub(crate) strays: f32,
    pub(crate) felt: f32,
    pub(crate) seed: u64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Root {
    pub(crate) at: V,
    pub(crate) normal: V,
    pub(crate) colour: V,
    pub(crate) length: f32,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Fibres {
    pub(crate) points: Vec<[f32; 4]>,
    pub(crate) colours: Vec<u32>,
}

struct Chances {
    spot: [f32; 2],
    own: [f32; 8],
}

struct Curl {
    long: f32,
    turn: f32,
    way: f32,
    rise: f32,
    clump: f32,
    frizz: f32,
    sway: f32,
    shade: f32,
}

fn hash(at: [i32; 3], salt: u32) -> V {
    let [mut x, mut y, mut z] = at.map(|c| {
        c.cast_unsigned()
            .wrapping_add(salt)
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223)
    });
    for shift in [16, 0] {
        x = x.wrapping_add(y.wrapping_mul(z));
        y = y.wrapping_add(z.wrapping_mul(x));
        z = z.wrapping_add(x.wrapping_mul(y));
        if shift > 0 {
            [x, y, z] = [x, y, z].map(|c| c ^ (c >> shift));
        }
    }
    [x, y, z].map(|c| real(c >> 8) / 16_777_216.0)
}

fn tuft(at: V) -> (V, V) {
    let low = at.map(|c| whole(c.floor()));
    let mut best = (f32::MAX, [0.0; 3], [0; 3]);
    for i in 0..27 {
        let cell = [
            low[0] + i % 3 - 1,
            low[1] + i / 3 % 3 - 1,
            low[2] + i / 9 - 1,
        ];
        let off = add([0.15; 3], mul(hash(cell, 0), 0.7));
        let to = sub(add(cell.map(cell_edge), off), at);
        let far = dot(to, to);
        if far < best.0 {
            best = (far, to, cell);
        }
    }
    (best.1, hash(best.2, 911))
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "a cell is a tuft's place on a ball a few hundred tufts across"
)]
fn cell_edge(cell: i32) -> f32 {
    cell as f32
}

pub(crate) fn packed(colour: V) -> u32 {
    let [r, g, b] = colour.map(|c| byte(c.clamp(0.0, 1.0).sqrt()));
    u32::from_le_bytes([r, g, b, 0])
}

fn hand(chance: f32) -> f32 {
    if chance > 0.5 { 1.0 } else { -1.0 }
}

fn chances(stream: &mut Stream) -> Chances {
    Chances {
        spot: std::array::from_fn(|_| stream.unit()),
        own: std::array::from_fn(|_| stream.unit()),
    }
}

impl Wool {
    fn stray(&self, own: &[f32; 8], tuft: V) -> Curl {
        Curl {
            long: self.length * (0.7 + 0.7 * own[3]),
            turn: hand(own[4]) * (0.5 + 0.5 * own[5]) * self.curl,
            way: own[1] * TAU,
            rise: 0.45 + 0.35 * own[6],
            clump: 0.0,
            frizz: 0.03,
            sway: hand(tuft[0]) * (0.9 + 0.7 * tuft[1]),
            shade: 0.90 + 0.14 * tuft[0] + 0.12 * own[4],
        }
    }

    fn short(&self, own: &[f32; 8]) -> Curl {
        Curl {
            long: self.short_coat * (0.6 + 0.8 * own[3]),
            turn: hand(own[4]) * (1.0 + 2.5 * own[5]),
            way: own[1] * TAU,
            rise: 0.25 + 0.5 * own[6],
            clump: 0.0,
            frizz: 0.03,
            sway: 0.0,
            shade: 0.90 + 0.12 * own[4],
        }
    }

    fn curled(&self, own: &[f32; 8], tuft: V) -> Curl {
        Curl {
            long: self.length * (0.75 + 0.5 * tuft[0]) * (0.82 + 0.25 * own[3]),
            turn: hand(tuft[2]) * (0.70 + 0.6 * tuft[0] + 0.12 * (own[5] - 0.5)) * self.curl,
            way: tuft[1] * TAU * 3.0 + (own[1] - 0.5) * 0.35,
            rise: self.rise * (0.85 + 0.3 * own[6]),
            clump: self.clump * (0.8 + 0.2 * own[2]),
            frizz: 0.018,
            sway: hand(tuft[0]) * (0.9 + 0.7 * tuft[1]),
            shade: 0.90 + 0.14 * tuft[0] + 0.12 * own[4],
        }
    }

    fn fibre(&self, root: &Root, own: &[f32; 8], out: &mut [[f32; 4]]) -> u32 {
        let (to, chance) = tuft(mul(root.at, 1.0 / self.tuft));
        let curl = if own[0] < self.strays {
            self.stray(own, chance)
        } else if own[0] < self.strays + self.felt {
            self.short(own)
        } else {
            self.curled(own, chance)
        };
        self.bend(root, &curl, (to, chance[2]), own, out);
        packed(mul(root.colour, curl.shade))
    }

    fn bend(
        &self,
        root: &Root,
        curl: &Curl,
        (to, phase): (V, f32),
        own: &[f32; 8],
        out: &mut [[f32; 4]],
    ) {
        let normal = root.normal;
        let down = if normal[1].abs() > 0.94 {
            [0.0, 0.0, 1.0]
        } else {
            [0.0, -1.0, 0.0]
        };
        let across = unit(cross(normal, down));
        let onward = cross(across, normal);
        let comb = add(mul(across, curl.way.sin()), mul(onward, curl.way.cos()));
        let side = cross(normal, comb);
        let inward = mul(sub(to, mul(normal, dot(to, normal))), self.tuft);
        let long = curl.long * root.length;
        let thick = 0.5 * self.width * (0.7 + 0.6 * own[2]);
        let (mut ahead, mut aside) = (0.0, 0.0);
        for (i, point) in (0..).zip(out) {
            let s = real(i) / real(SEGMENTS);
            let up = long * curl.rise * (1.0 - (1.0 - s).powi(2)) * (1.0 - 0.25 * s);
            let wild = curl.frizz * long * s.min(0.6);
            let wild_ahead = wild * (9.0 * s + 40.0 * own[6]).sin();
            let wild_aside = wild * (8.0 * s + 40.0 * own[7]).cos();
            let lie = add(mul(comb, ahead + wild_ahead), mul(side, aside + wild_aside));
            let gather = mul(inward, curl.clump * (3.0 * s).min(1.0));
            let [x, y, z] = add(add(add(root.at, mul(normal, up)), lie), gather);
            *point = [x, y, z, thick * (1.0 - 0.5 * s * s)];
            let turned = curl.turn * s + curl.sway * (TAU * (s + phase)).sin();
            ahead += turned.cos() * long / real(SEGMENTS);
            aside += turned.sin() * long / real(SEGMENTS);
        }
    }

    pub(crate) fn grow(&self, count: usize, root: impl Fn([f32; 2]) -> Root + Sync) -> Fibres {
        let mut streams = Streams::new(Seed(self.seed));
        let stream = streams.of(StreamName("wool"));
        let chances: Vec<Chances> = (0..count).map(|_| chances(stream)).collect();
        let mut fibres = Fibres {
            points: vec![[0.0; 4]; count * POINTS],
            colours: vec![0; count],
        };
        let share = count.div_ceil(THREADS).max(1);
        std::thread::scope(|scope| {
            let points = fibres.points.chunks_mut(share * POINTS);
            let colours = fibres.colours.chunks_mut(share);
            for ((chances, points), colours) in chances.chunks(share).zip(points).zip(colours) {
                let root = &root;
                scope.spawn(move || {
                    let fibres = points.chunks_mut(POINTS).zip(colours);
                    for (chance, (points, colour)) in chances.iter().zip(fibres) {
                        *colour = self.fibre(&root(chance.spot), &chance.own, points);
                    }
                });
            }
        });
        fibres
    }
}
