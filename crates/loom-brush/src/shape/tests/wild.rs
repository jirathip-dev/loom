use crate::shape::wild;
use crate::tests::plain::{Faces, Spot, bits, part, round, same, share, turned, up, v};
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

#[derive(Default)]
struct Plant(Faces);

impl Plant {
    fn sheet(&mut self, normal: DVec3, corners: [(DVec3, DVec3, DVec2); 3]) {
        let [a, b, c] = corners.map(|(at, colour, uv)| Spot {
            at,
            normal: normal.normalize(),
            uv,
            colour,
        });
        self.0.extend([[a, b, c], [a, c, b]]);
    }

    fn leaf(&mut self, normal: DVec3, corners: [(DVec3, DVec3); 3]) {
        let above = corners.map(|(at, colour)| (at, colour, DVec2::new(at.x, at.z)));
        self.sheet(normal, above);
    }

    fn blade(
        &mut self,
        path: impl Fn(f64) -> DVec3,
        [across, normal]: [DVec3; 2],
        [foot, tip]: [DVec3; 2],
    ) {
        let long = (path(1.) - path(0.)).length();
        let at = |t: f64, share: f64| {
            let place = path(t) + share * across;
            let colour = foot * (1. - t) + tip * t;
            (place, colour, DVec2::new(share * across.length(), t * long))
        };
        let bend = 1. - 0.62 * 0.58;
        let (left, right) = (at(0., -1.), at(0., 1.));
        let (low, high, end) = (at(0.58, -bend), at(0.58, bend), at(1., 0.));
        self.sheet(normal, [left, high, right]);
        self.sheet(normal, [left, low, high]);
        self.sheet(normal, [low, end, high]);
    }
}

fn beside(out: DVec3) -> DVec3 {
    v(-out.z, 0., out.x)
}

struct Branch {
    out: DVec3,
    reach: f64,
    start: f64,
    droop: f64,
    light: f64,
    width: f64,
}

impl Branch {
    fn of(layer: i32, layers: i32, i: i32, count: i32) -> Self {
        let (f, seed) = (part(layer, layers), bits(i + 24, layer + 83));
        let turn = part(i, count) + 0.38 * f64::from(layer);
        let radius = 0.5 * (1. - f).powf(0.82) + 0.035;
        let reach = radius * (0.74 + 0.36 * share(seed, 0));
        Self {
            out: round(TAU * turn + 0.35 * share(seed, 4) - 0.175),
            reach,
            start: 0.19 + 0.74 * f + 0.022 * share(seed, 9),
            droop: 0.15 - 0.12 * f + 0.04 * share(seed, 12),
            light: (0.72 + 0.34 * share(seed, 7)) * (0.66 + 0.4 * f),
            width: (reach * (0.36 + 0.14 * f)).min(0.105),
        }
    }

    fn at(&self, t: f64) -> DVec3 {
        let sunk = self.droop * if t > 0.25 { t * t } else { t / 4. };
        self.out * self.reach * t + up(self.start + 0.045 * t - sunk)
    }

    fn green(&self, t: f64) -> DVec3 {
        let tone = self.light * (0.26 + 0.76 * t);
        v(0.8 + 0.2 * t, 1., 0.95 - 0.12 * t) * tone
    }
}

fn pine(layers: i32, pairs: i32) -> Faces {
    let mut plant = Plant::default();
    let shade = v(0.09, 0.12, 0.10);
    for i in 0..9 {
        let [one, next] = [i, i + 1].map(|i| turned(i, 9) * 0.25);
        let base = [one, next].map(|at| (at + up(0.2), shade));
        let top = (up(0.84), shade * 1.6);
        plant.leaf(one + next + up(0.2), [base[0], base[1], top]);
    }
    for layer in 0..layers {
        let crowd = 0.95 * f64::from(layers);
        let many = crowd + (5. - crowd) * part(layer, layers);
        let count = (0..1_000).find(|n| f64::from(*n) + 0.5 > many).unwrap_or(0);
        for i in 0..count {
            let branch = Branch::of(layer, layers, i, count);
            let (out, side, every) = (branch.out, beside(branch.out), 1. / f64::from(pairs));
            for j in 0..pairs {
                let t = (f64::from(j) + 0.35) * every;
                for hand in [-1., 1.] {
                    let sag = 0.018 + 0.03 * share(bits(j + 9, i + 17 * layer), 0);
                    let wide = hand * branch.width * (1. - 0.74 * t);
                    let tip = branch.at(t + 1.125 * every) + side * wide - up(sag);
                    let from = branch.at((t - 0.63 * every).max(0.));
                    plant.leaf(
                        0.8 * out + up(0.8) + 0.4 * hand * side,
                        [
                            (from, branch.green(0.55 * t)),
                            (branch.at(t + 0.675 * every), branch.green(0.7 * t + 0.12)),
                            (tip, branch.green((t + 0.42).min(1.))),
                        ],
                    );
                }
            }
            let (neck, half) = (branch.at(0.8), side * branch.width * 0.17);
            let [left, right] = [neck - half, neck + half].map(|at| (at, branch.green(0.7)));
            let end = (branch.at(1.1), branch.green(1.));
            plant.leaf(out + up(0.8), [left, right, end]);
        }
    }
    plant.0
}

fn grass() -> Faces {
    let mut plant = Plant::default();
    for i in 0..24 {
        let seed = bits(i + 8, 7);
        let angle = TAU * share(seed, 0);
        let foot = round(2.7 * angle) * 0.42 * share(seed, 15);
        let (tall, lean) = (0.4 + 0.6 * share(seed, 5), 0.12 + 0.3 * share(seed, 10));
        let (out, dry) = (round(angle), share(seed, 9));
        plant.blade(
            |t| foot + out * lean * t.powi(2) + up(tall * t * (1. - 0.18 * t)),
            [beside(out) * 0.026, up(1.) + 0.3 * out],
            [
                v(0.26, 0.36, 0.2),
                v(0.76 + 0.24 * dry, 0.86 + 0.08 * dry, 0.54 + 0.18 * dry),
            ],
        );
    }
    plant.0
}

fn fern() -> Faces {
    let mut plant = Plant::default();
    for i in 0..9 {
        let seed = bits(i + 60, 21);
        let out = round(TAU * part(i, 9) + 0.5 * share(seed, 0));
        let (reach, tall) = (0.4 + 0.2 * share(seed, 6), 0.55 + 0.35 * share(seed, 11));
        let path = |t: f64| out * reach * t + up(tall * t * (1.7 - 1.25 * t));
        let light = 0.72 + 0.28 * share(seed, 14);
        for j in 1..=8 {
            let t = part(j, 9);
            let wide = 0.19 - 0.17 * t.powi(2);
            let green = v(0.62 + 0.2 * t, 1., 0.42) * light;
            for side in [-beside(out), beside(out)] {
                let tip = path(t + 0.07) + side * wide - up(0.035);
                plant.leaf(
                    up(1.) + 0.4 * out + 0.3 * side,
                    [
                        (path(t - 0.075), green * 0.42),
                        (path(t + 0.045), green * 0.5),
                        (tip, green),
                    ],
                );
            }
        }
    }
    plant.0
}

fn bunch(tint: fn(f64) -> DVec3) -> Faces {
    let mut plant = Plant::default();
    for i in 0..190 {
        let seed = bits(i + 5, 97);
        let y = 1. - 1.12 * (f64::from(i) + 0.5) / 190.;
        let dir = round(2.399 * f64::from(i)) * (1. - y * y).max(0.).sqrt() + up(y);
        let wave = (5.1 * dir.x + 3.7 * dir.z).sin() * (4.3 * dir.y + 1.).cos();
        let old = share(seed, 3);
        let out = (0.8 + 0.2 * wave) * (0.72 + 0.3 * old);
        let at = v(0.46 * dir.x, 0.56 * dir.y, 0.46 * dir.z) * out + up(0.26);
        let twist = v(-dir.z, 0., dir.x) * (share(seed, 0) - 0.5);
        let along = (twist + 0.35 * dir - up(0.25)).normalize();
        let across = along.cross(dir).normalize() * (0.052 + 0.02 * share(seed, 8));
        let tone = (0.36 + 0.64 * old) * (0.62 + 0.38 * y.max(0.));
        let hue = tint(0.3 * share(seed, 12)) * tone;
        let mid = at + 0.014 * dir;
        for side in [mid - across, mid + across] {
            let (foot, tip) = ((at - 0.075 * along, hue * 0.6), (at + 0.095 * along, hue));
            plant.leaf(dir + up(0.35), [foot, (side, hue), tip]);
        }
    }
    plant.0
}

fn litter() -> Faces {
    let mut plant = Plant::default();
    let spot = |seed, high| round(TAU * share(seed, 0)) * 0.52 * share(seed, 13).sqrt() + up(high);
    for i in 0..26 {
        let seed = bits(i + 3, 151);
        let (at, along) = (spot(seed, 0.018), round(9. * share(seed, 7)));
        let hue = match seed % 3 {
            0 => v(0.38, 0.20, 0.09),
            1 => v(0.36, 0.28, 0.13),
            _ => v(0.20, 0.13, 0.08),
        };
        let size = 0.032 + 0.03 * share(seed, 10);
        let edge = at + (beside(along) + up(0.12)) * size * 0.6;
        let (foot, tip) = (at - along * size, at + along * size * 1.3);
        plant.leaf(
            up(1.) + 0.2 * along,
            [(foot, hue), (edge, hue), (tip, hue * 0.8)],
        );
    }
    for i in 0..7 {
        let seed = bits(i + 40, 163);
        let (at, along) = (spot(seed, 0.022), round(7. * share(seed, 7)));
        let bark = v(0.15, 0.11, 0.08);
        plant.blade(
            |t| at + along * (0.24 * t - 0.12) + up(0.03 * t),
            [beside(along) * 0.013, up(1.)],
            [bark, bark * 1.5],
        );
    }
    plant.0
}

fn flower() -> Faces {
    let mut plant = Plant::default();
    for i in 0..9 {
        let seed = bits(i + 14, 181);
        let foot = round(TAU * share(seed, 0)) * 0.46 * share(seed, 9);
        let top = round(5. * share(seed, 5)) * 0.12 + up(0.5 + 0.5 * share(seed, 12));
        let stem = v(0.13, 0.22, 0.05);
        plant.blade(
            |t| foot + top * t,
            [round(6. * share(seed, 0)) * 0.018, up(1.)],
            [stem * 0.6, stem],
        );
        let petals = [
            v(0.92, 0.88, 0.76),
            v(0.86, 0.55, 0.10),
            v(0.42, 0.26, 0.68),
        ];
        let petal = petals.into_iter().cycle().zip(0..=i).last();
        let petal = petal.map_or(DVec3::ZERO, |(petal, _)| petal);
        for k in 0..5 {
            let edge = |more: f64| {
                let out = round(TAU * (part(k, 5) + more / 5.));
                (foot + top + 0.105 * out + up(0.02), petal)
            };
            plant.leaf(up(1.), [(foot + top, petal * 0.55), edge(0.), edge(0.85)]);
        }
    }
    plant.0
}

fn reed() -> Faces {
    let mut plant = Plant::default();
    for i in 0..17 {
        let seed = bits(i + 31, 199);
        let out = round(TAU * share(seed, 0));
        let foot = round(17. * share(seed, 4)) * 0.3 * share(seed, 8);
        let (tall, lean) = (0.6 + 0.4 * share(seed, 12), 0.08 + 0.2 * share(seed, 2));
        let path = |t: f64| foot + out * lean * t.powi(2) + up(tall * t);
        plant.blade(
            path,
            [beside(out) * 0.02, up(0.7) + out],
            [v(0.2, 0.3, 0.14), v(0.82, 0.84, 0.44)],
        );
        if [0, 4, 8, 12, 16].contains(&i) {
            for turn in [0., 2.1, 4.2] {
                let brown = v(0.34, 0.17, 0.08);
                plant.blade(
                    |t| path(0.96) + up(0.17 * t - 0.05),
                    [round(turn) * 0.03, out + up(0.4)],
                    [brown, brown * 1.4],
                );
            }
        }
    }
    plant.0
}

#[test]
fn what_grows_is_where_a_second_account_puts_it() {
    for (layers, pairs) in [(20, 9), (10, 5), (7, 3)] {
        let name = format!("a pine of {layers}");
        same(&name, &wild::pine(layers, pairs), &pine(layers, pairs));
    }
    same("grass", &wild::grass(), &grass());
    same("fern", &wild::fern(), &fern());
    same(
        "shrub",
        &wild::shrub(),
        &bunch(|warm| v(0.66 + warm, 1., 0.46)),
    );
    let blossom = bunch(|warm| {
        if warm > 0.27 {
            v(0.42, 0.62, 0.26)
        } else {
            DVec3::splat(0.9 + 0.3 * warm)
        }
    });
    same("blossom", &wild::blossom(), &blossom);
    same("litter", &wild::litter(), &litter());
    same("flowers", &wild::flower(), &flower());
    same("reeds", &wild::reed(), &reed());
}
