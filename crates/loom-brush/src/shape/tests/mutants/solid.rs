use crate::shape::{basic, carve, hull::hull};
use crate::tests::plain::{
    Faces, Spot, bits, grid, part, round, same, share, smooth, turned, turned_over, up, v,
};
use glam::DVec3;
use loom_render::Vec3;
use std::f64::consts::{PI, TAU};

const FRESH: DVec3 = DVec3::new(1., 0.97, 0.92);
const DUSTY: DVec3 = DVec3::new(0.74, 0.71, 0.66);
const MOSS: DVec3 = DVec3::new(0.34, 0.47, 0.13);

fn spot(at: DVec3, normal: DVec3, uv: [f64; 2], colour: DVec3) -> Spot {
    Spot {
        at,
        normal: normal.normalize_or(DVec3::Y),
        uv: uv.into(),
        colour,
    }
}

fn joined(all: impl IntoIterator<Item = Faces>) -> Faces {
    all.into_iter().flatten().collect()
}

fn lumps(at: DVec3, channel: i32) -> f64 {
    let cell = at.floor();
    let near = (at - cell).to_array().map(|t| smooth(0., 1., t));
    let [x, y, z] = cell.as_ivec3().to_array();
    let corners = (0..8).map(|n| [n % 2, n / 2 % 2, n / 4]);
    let weighed = corners.map(|ends| {
        let sides = ends.iter().zip(near);
        let weights = sides.map(|(end, t)| if *end == 1 { t } else { 1. - t });
        let [along, high, aside] = ends;
        let seed = bits(x + along + 59 * (z + aside), y + high + 83 * channel);
        weights.product::<f64>() * share(seed, 0)
    });
    weighed.sum()
}

fn sides() -> [[DVec3; 3]; 6] {
    let (x, y, z) = (DVec3::X, DVec3::Y, DVec3::Z);
    [
        [x, z, -y],
        [y, x, -z],
        [z, x, y],
        [-x, z, y],
        [-y, x, z],
        [-z, x, -y],
    ]
}

fn cube<const N: usize>(axis: [f64; N], corner: impl Fn(DVec3, DVec3, [f64; 2]) -> Spot) -> Faces {
    let last = i32::try_from(N).unwrap_or(0) - 1;
    let place = |n: i32| usize::try_from(n).ok().and_then(|n| axis.get(n));
    let place = |n| place(n).copied().unwrap_or(f64::NAN);
    joined(sides().map(|[out, u, w]| {
        grid(last, last, |i, j| {
            let uv = [place(i), place(j)];
            corner(out, out * 0.5 + u * uv[0] + w * uv[1], uv)
        })
    }))
}

fn soft_block() -> Faces {
    cube([-0.5, -0.43, 0.43, 0.5], |_, at, uv| {
        let core = at.clamp(DVec3::splat(-0.43), DVec3::splat(0.43));
        let out = (at - core).normalize();
        spot(core + out * 0.07, out, uv, DVec3::ONE)
    })
}

fn masonry(moss: f64) -> Faces {
    cube(
        [-0.5, -0.46, -0.4, -0.16, 0.16, 0.4, 0.46, 0.5],
        |_, at, uv| {
            let core = at.clamp(DVec3::splat(-0.42), DVec3::splat(0.42));
            let out = (at - core).normalize();
            let bevel = 1. - out.abs().max_element();
            let chip = smooth(0., 0.22, bevel) * lumps(at * 4.3 + 9., 1);
            let deep = 0.08 - 0.055 * chip - 0.022 * lumps(at * 3. + 5., 2);
            let damp = 0.72 + 0.28 * smooth(-0.5, 0.1, at.y + 0.3 * lumps(at * 5., 3));
            let fresh = 0.25 + 0.75 * smooth(0.02, 0.16, bevel);
            let face = (DUSTY + (FRESH - DUSTY) * fresh) * damp;
            let green = MOSS * (0.7 + 0.6 * lumps(at * 9., 5));
            let cover = moss * smooth(0.72, 0.88, at.y + 0.62 * lumps(at * 4.1, 4));
            let colour = face * (1. - cover) + green * cover;
            spot(core + out * deep, out, uv, colour)
        },
    )
}

fn cuts(form: i32) -> Vec<(DVec3, f64)> {
    let cut = |i: i32| {
        let seed = bits(i + 7 * form, 211 + form);
        let y = 1. - (2. * f64::from(i) + 1.) / 15.;
        let out = round(2.399 * f64::from(i) + 0.7 * share(seed, 0)) * (1. - y * y).sqrt() + up(y);
        (out, 0.36 + 0.13 * share(seed, 11))
    };
    (0..15).map(cut).collect()
}

fn reach(cuts: &[(DVec3, f64)], dir: DVec3) -> (f64, f64) {
    let facing = cuts.iter().map(|(out, off)| (out.dot(dir), off));
    let ends = facing.filter(|(facing, _)| *facing > 0.05);
    let mut ends: Vec<f64> = ends.map(|(facing, off)| off / facing).collect();
    ends.extend([0.6; 2]);
    ends.sort_by(f64::total_cmp);
    let [near, next, ..] = ends[..] else {
        unreachable!("two at least")
    };
    let edge = 1. - ((next - near) / 0.055).min(1.);
    (near - 0.016 * edge * edge, edge)
}

fn rock(columns: i32, rows: i32, form: i32, moss: f64) -> Faces {
    let cuts = cuts(form);
    grid(columns, rows, |i, j| {
        let down = PI * part(j, rows);
        let dir = turned(i, columns) * down.sin() + up(down.cos());
        let (far, edge) = reach(&cuts, dir);
        let at = dir * far;
        let east = v(-dir.z, 0., dir.x).normalize_or(DVec3::X);
        let north = east.cross(dir);
        let [e, w, n, s] = [east, -east, north, -north].map(|to| {
            let dir = (dir + to * 0.045).normalize();
            dir * reach(&cuts, dir).0
        });
        let out = (e - w).cross(n - s).normalize();
        let out = out * out.dot(dir).signum();
        let dry = 0.62 + 0.38 * smooth(-0.42, -0.1, at.y);
        let light = (0.76 + 0.3 * lumps(at * 5.3 + 3., 6)) * dry;
        let stone = (DUSTY + (FRESH - DUSTY) * (0.2 + 0.8 * edge)) * light;
        let damp = out.y + 0.9 * lumps(at * 4.6 + 11., 7) - 0.378;
        let cover = moss * smooth(0.55, 0.95, damp);
        let green = MOSS * (0.62 + 0.7 * lumps(at * 11., 8));
        let uv = [part(i, columns), part(j, rows)];
        spot(at, out, uv, stone * (1. - cover) + green * cover)
    })
}

fn moss() -> Faces {
    grid(22, 6, |i, j| {
        let (out, r) = (turned(i, 22), part(j, 6));
        let flat = out * r * (0.27 + 0.26 * lumps(out * 2.6 + 4., 9));
        let high = 0.42 * (1. - r * r).sqrt() * (0.7 + 0.6 * lumps(flat * 13. + 2., 10));
        let at = flat + up(high - 0.06);
        let tone = 0.3 + 0.52 * lumps(at * 12. + 7., 11);
        let normal = v(1.6 * at.x, 2.4 * at.y + 0.35, 1.6 * at.z);
        spot(at, normal, [2. * at.x, 2. * at.z], v(0.86, 1., 0.66) * tone)
    })
}

fn end(
    high: f64,
    face: f64,
    sides: i32,
    rim: impl Fn(i32) -> DVec3,
    colour: impl Fn(i32) -> f64,
) -> Faces {
    let slice = |i: i32| {
        let two = [rim(i), rim((i + 1) % sides)].map(|at| at.with_y(high));
        let [from, to] = if face > 0. { [two[1], two[0]] } else { two };
        let colour = DVec3::splat(colour(i));
        [up(high), from, to].map(|at| spot(at, up(face), [at.x, at.z], colour))
    };
    (0..sides).map(slice).collect()
}

fn trunk() -> Faces {
    let girth = |i: i32, high: f64| {
        let foot = (1. - high).powi(5);
        let roots = 1. + (3. * TAU * part(i, 15)).cos();
        turned(i, 15) * (0.5 - 0.26 * high + foot * (0.24 + 0.31 * roots))
    };
    let bark = grid(15, 7, |i, j| {
        let (high, out) = (part(j, 7), turned(i, 15));
        let damp = high + 0.4 * lumps(out * 1.7 + 6., 12);
        let green = 0.6 * (1. - smooth(0.2, 0.55, damp));
        let tone = 0.62 + 0.38 * smooth(0., 0.25, high);
        let colour = DVec3::splat(tone) * (1. - green) + MOSS * 1.25 * green;
        let normal = out + up(0.12 + 0.8 * (1. - high).powi(5));
        let at = girth(i, high) + up(high - 0.5);
        spot(at, normal, [part(i, 15), high], colour)
    });
    joined([
        turned_over(bark),
        end(-0.5, -1., 15, |i| girth(i, 0.), |_| 0.62),
        end(0.5, 1., 15, |i| girth(i, 1.), |_| 1.),
    ])
}

fn lathe(profile: &[f64], sides: i32, colour: impl Fn(f64) -> DVec3) -> Faces {
    let rows = i32::try_from(profile.len()).unwrap_or(0) - 1;
    let wide = |j: i32| {
        let mut all = profile.iter().zip(0..);
        let known = all.find(|(_, n)| *n == j.clamp(0, rows));
        known.map_or(f64::NAN, |(wide, _)| *wide)
    };
    grid(sides, rows, |i, j| {
        let (out, high) = (turned(-i, sides), part(j, rows));
        let (low, top) = ((j - 1).max(0), (j + 1).min(rows));
        let normal = out * part(top - low, rows) + up(wide(low) - wide(top));
        let at = out * wide(j) + up(high - 0.5);
        spot(at, normal, [part(i, sides), high], colour(high))
    })
}

fn flame() -> Faces {
    let colour = |t: f64| {
        let hue = v(1., 0.92 - 0.55 * t, 0.62 - 0.55 * t.sqrt());
        hue.max(DVec3::ZERO) * (1.05 - 0.4 * t)
    };
    let foot = end(-0.5, -1., 12, |i| turned(i, 12) * 0.05, |_| 1.);
    let foot = foot.into_iter().map(|face| {
        face.map(|one| Spot {
            colour: colour(0.),
            ..one
        })
    });
    let sides = lathe(&[0.05, 0.36, 0.5, 0.42, 0.25, 0.09, 0.], 12, colour);
    joined([sides, foot.collect()])
}

fn barrel() -> Faces {
    let profile = [0.40, 0.455, 0.49, 0.5, 0.49, 0.455, 0.40];
    let rim = |i| turned(i, 24) * 0.4;
    let plank = |i: i32| if i % 4 < 2 { 0.92 } else { 0.72 };
    let bent = |t: f64| DVec3::splat(0.72 + 0.28 * (t * PI).sin());
    joined([
        lathe(&profile, 24, bent),
        end(0.5, 1., 24, rim, plank),
        end(-0.5, -1., 24, rim, |_| 0.72),
    ])
}

fn drum(top: f64) -> Faces {
    joined([
        lathe(&[0.5, top], 20, |_| DVec3::ONE),
        end(0.5, 1., 20, |i| turned(i, 20) * top, |_| 1.),
        end(-0.5, -1., 20, |i| turned(i, 20) * 0.5, |_| 1.),
    ])
}

fn sphere(columns: i32, rows: i32, nap: f64) -> Faces {
    grid(columns, rows, |i, j| {
        let down = PI * part(j, rows);
        let out = turned(i, columns) * down.sin() + up(down.cos());
        let own = if j % rows == 0 { 0 } else { i % columns };
        let dent = nap * share(bits(own, j + 401), 0);
        let uv = [part(i, columns), part(j, rows)];
        spot(out * (0.5 - dent), out, uv, DVec3::splat(1. - 4. * dent))
    })
}

fn strip(steps: i32, colour: DVec3, edges: impl Fn(i32) -> [DVec3; 2]) -> Faces {
    grid(steps, 1, |i, j| {
        let [one, other] = edges(i);
        let along = edges((i + 1).min(steps))[0] - edges((i - 1).max(0))[0];
        let (at, wide) = if j == 0 {
            (one, 0.)
        } else {
            (other, one.distance(other))
        };
        spot(at, along.cross(other - one), [part(i, steps), wide], colour)
    })
}

fn cloth(hand: f64, i: i32, j: i32, inside: bool) -> DVec3 {
    let (z, t) = (part(i, 18) - 0.5, part(j, 10));
    let slack = (t * PI).sin() * (0.05 + 0.03 * (21. * z).sin());
    let hem = 0.045 * (5. * PI * z).cos().abs() * t.powi(6);
    let skin = if inside { 0.018 } else { 0. };
    let ridge = 1.35 + 0.28 * z * z;
    let wide = 0.02 + 1.02 * t - slack - skin;
    let high = ridge * (1. - t) + hem - slack / 2. - skin;
    v(hand * wide, high, 2.36 * z)
}

fn tent() -> Faces {
    let half = |k: i32| if k < 11 { (-1., 10 - k) } else { (1., k - 11) };
    let skin = |inside: bool| {
        grid(18, 21, |i, k| {
            let (hand, j) = half(k);
            let edge = |i: i32, j: i32| cloth(hand, i.clamp(0, 18), j.clamp(0, 10), inside);
            let down = edge(i, j + 1) - edge(i, j - 1);
            let out = down.cross(edge(i + 1, j) - edge(i - 1, j)).normalize();
            let away = if inside { -hand } else { hand };
            let out = if out.x * away < 0. { -out } else { out };
            let stripe = if i % 6 < 3 { 1. } else { 0.74 };
            let soil = 1. - 0.45 * smooth(0.72, 1., part(j, 10));
            let shade = if inside { 0.6 } else { 1. };
            let uv = [part(i, 6), part(k, 5)];
            let colour = v(1., 0.97, 0.9) * stripe * soil * shade;
            spot(edge(i, j), out, uv, colour)
        })
    };
    let over = |i: i32, k: i32| {
        let (hand, j) = half(k);
        [false, true].map(|inside| cloth(hand, i, j, inside))
    };
    let turn = |[a, b]: [DVec3; 2]| [b, a];
    let (hem, gable) = (v(0.5, 0.485, 0.45), v(0.7, 0.679, 0.63));
    joined([
        skin(false),
        turned_over(skin(true)),
        strip(18, hem, |i| turn(over(i, 0))),
        strip(18, hem, |i| over(i, 21)),
        strip(21, gable, |k| over(0, k)),
        strip(21, gable, |k| turn(over(18, k))),
    ])
}

fn planking(t: f64, u: f64, inside: bool) -> DVec3 {
    let (end, shell) = (2. * t - 1., if inside { 0.05 } else { 0. });
    let blunt = if t > 0.5 { 2.3 } else { 3.6 };
    let wide = 0.5 * (1. - end.abs().powf(blunt)).max(0.).powf(0.62) - shell;
    let rim = 0.16 * end * end;
    let deep = (0.42 + rim - 0.3948 * end.powi(4) - shell).max(0.02);
    let low = rim - deep * (1. - u * u).max(0.).powf(0.55);
    let least = if inside { 0.4 * rim - 0.203 } else { low };
    let across = u.abs().powf(0.72).copysign(u);
    v(
        wide.max(0.) * across,
        low.max(least),
        (t - 0.5) * (1. - shell),
    )
}

fn boat() -> Faces {
    let at = |i: i32, j: i32, inside: bool| {
        let u = part(j.clamp(0, 12), 6) - 1.;
        planking(part(i.clamp(0, 28), 28), u, inside)
    };
    let skin = |inside: bool| {
        grid(28, 12, |i, j| {
            let across = at(i, j + 1, inside) - at(i, j - 1, inside);
            let along = at(i + 1, j, inside) - at(i - 1, j, inside);
            let out = across.cross(along).normalize_or(-DVec3::Y);
            let out = if inside { -out } else { out };
            let board = if j % 3 == 0 { 0.86 } else { 1. };
            let shade = if inside { 0.8 } else { 1. };
            let uv = [part(j, 4), part(i, 8)];
            spot(at(i, j, inside), out, uv, DVec3::splat(board * shade))
        })
    };
    let wood = DVec3::splat(0.86);
    joined([
        turned_over(skin(false)),
        skin(true),
        strip(28, wood, |i| [at(i, 0, false), at(i, 0, true)]),
        strip(28, wood, |i| [at(i, 12, true), at(i, 12, false)]),
    ])
}

fn wedge() -> Faces {
    let (a, b, c) = (DVec3::ZERO, DVec3::Z, DVec3::X);
    let flat = |corners: [DVec3; 3], high: f64| {
        corners.map(|at| spot(at + up(high), up(high), [at.x, at.z], DVec3::ONE))
    };
    let upright = |from: DVec3, to: DVec3, out: DVec3| {
        let [one, two, three, four] = [from - up(0.5), to - up(0.5), to + up(0.5), from + up(0.5)];
        [[one, two, three], [one, three, four]]
            .map(|corners| corners.map(|at| spot(at, out, [at.x - at.z, at.y], DVec3::ONE)))
    };
    let mut faces = vec![flat([a, b, c], 0.5), flat([a, c, b], -0.5)];
    faces.extend(upright(a, b, -DVec3::X));
    faces.extend(upright(b, c, DVec3::X + DVec3::Z));
    faces.extend(upright(c, a, -DVec3::Z));
    faces
}

fn hoop() -> Faces {
    let at = |i: i32, wide: f64| {
        let at = turned(i, 48) * wide;
        spot(at, DVec3::Y, [at.x, at.z], DVec3::ONE)
    };
    let step = |i: i32| {
        let [a, b, c, d] = [at(i, 0.45), at(i, 0.5), at(i + 1, 0.45), at(i + 1, 0.5)];
        [[a, c, b], [b, c, d]]
    };
    (0..48).flat_map(step).collect()
}

#[test]
fn what_is_turned_on_a_lathe_or_built_of_sides_is_where_a_second_account_puts_it() {
    same("block", &basic::block(), &soft_block());
    same("ball", &basic::sphere(22, 14, 0.), &sphere(22, 14, 0.));
    let fluff = sphere(34, 22, 0.022);
    same("fluff", &basic::sphere(34, 22, 0.022), &fluff);
    same("post", &basic::round(0.5), &drum(0.5));
    same("cone", &basic::round(0.04), &drum(0.04));
    same("corner", &basic::corner(), &wedge());
    same("ring", &basic::ring(), &hoop());
    same("flame", &carve::flame(), &flame());
    same("barrel", &carve::barrel(), &barrel());
    let (vase, white) = ([0.4_f32, 0.5, 0.2], |_: f32| Vec3::ONE);
    let plain = lathe(&[0.4, 0.5, 0.2], 7, |_| DVec3::ONE);
    same("vase", &basic::lathe(&vase, 7, white), &plain);
}

#[test]
fn what_is_carved_is_where_a_second_account_puts_it() {
    same("masonry", &carve::block(0.), &masonry(0.));
    same("mossy", &carve::block(1.), &masonry(1.));
    for (columns, rows, form, cover) in [(34, 22, 1, 0.86_f32), (20, 13, 3, 0.86), (11, 7, 2, 0.)] {
        let plain = rock(columns, rows, form, f64::from(cover));
        same("rock", &carve::rock(columns, rows, form, cover), &plain);
    }
    same("moss", &carve::moss(), &moss());
    same("trunk", &carve::trunk(), &trunk());
    same("tent", &carve::tent(), &tent());
    same("hull", &hull(), &boat());
}
