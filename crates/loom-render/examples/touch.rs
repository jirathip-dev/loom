#![forbid(unsafe_code)]

use std::error::Error;
use std::io::{self, Write};
use std::time::Instant;

use loom_procgen::{Bake, sdf_capsule, sdf_smooth_min, sdf_sphere};
use loom_render::{Coat, Level, Mat4, Posed, Skin, Touchable, Vec2, Vec3, Vertex, touch};

const TURNS: u8 = 9;
const RUNS: u8 = 10;

fn vertex(at: Vec3, normal: Vec3) -> Vertex {
    Vertex {
        at: at.to_array(),
        normal: normal.to_array(),
        uv: [0.0; 2],
        colour: [255; 4],
    }
}

fn limb() -> Result<Touchable, Box<dyn Error>> {
    let field = |p: Vec3| {
        let arm = sdf_capsule(p, Vec3::X * -0.3, Vec3::X * 0.3, 0.05);
        sdf_smooth_min(arm, sdf_sphere(p, Vec3::X * 0.32, 0.08), 0.03)
    };
    let bake = Bake {
        low: Vec3::new(-0.4, -0.1, -0.1),
        high: Vec3::new(0.45, 0.1, 0.1),
        cell: 0.006,
        crevice: 0.0,
    };
    let mesh = bake.mesh(&field)?;
    let corners = mesh.at.iter().zip(&mesh.normal);
    let vertices: Vec<Vertex> = corners.map(|(at, normal)| vertex(*at, *normal)).collect();
    let pulled = mesh.at.iter().map(|at| {
        let far = (at.x / 0.1 + 0.5).clamp(0.0, 1.0);
        Skin {
            joints: [0, 1, 0, 0],
            weights: [1.0 - far, far, 0.0, 0.0],
        }
    });
    let thing = Touchable::skinned(&vertices, &pulled.collect::<Vec<_>>(), &mesh.index);
    let palm = thing.pose(Mat4::IDENTITY, &[]);
    let palm = palm.and_then(|posed| posed.nearest(Vec3::new(0.32, -1.0, 0.0)));
    let coat = Coat {
        length: 0.012,
        ..Coat::default()
    };
    let names = palm.map(|spot| ("palm", spot));
    Ok(thing.with_coat(&coat, &[]).with_names(names))
}

fn leaf() -> Touchable {
    let cells = 40_u8;
    let part = |i: u8| f32::from(i) / f32::from(cells) - 0.5;
    let rows = (0..=cells).flat_map(|j| (0..=cells).map(move |i| (part(i), part(j))));
    let bowl = |(x, z): (f32, f32)| vertex(Vec3::new(x, x * x + z * z * 0.5, z), Vec3::Y);
    let vertices: Vec<Vertex> = rows.map(bowl).collect();
    let row = u32::from(cells) + 1;
    let starts = (0..row - 1).flat_map(|j| (0..row - 1).map(move |i| j * row + i));
    let quads = starts.flat_map(|a| [a, a + row, a + 1, a + 1, a + row, a + row + 1]);
    Touchable::mesh(&vertices, &quads.collect::<Vec<_>>())
}

fn report(out: &mut impl Write, name: &str, [one, other]: [&Posed; 2]) -> io::Result<()> {
    for (how, level) in [("exact", Level::Exact), ("live", Level::LIVE)] {
        let mut took = f32::MAX;
        let mut met = None;
        for _ in 0..RUNS {
            let start = Instant::now();
            met = touch(one, other, 1.0, level);
            took = took.min(start.elapsed().as_secs_f32() * 1e3);
        }
        let Some(met) = met else { continue };
        let tips = met.tips.map_or(f32::NAN, |tips| tips.gap) * 1e3;
        let (skin, way) = (met.skin.gap * 1e3, met.skin.way);
        writeln!(
            out,
            "{name}, {how:>5}: skin {skin:8.2} mm, tips {tips:8.2} mm, way {way:.2}, {took:.3} ms"
        )?;
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut out = io::stdout().lock();
    let (limb, leaf) = (limb()?, leaf());
    let palm = limb.named("palm").ok_or("no palm")?;
    let hung = leaf.pose(Mat4::IDENTITY, &[]).ok_or("no leaf")?;
    let mut before: Option<Posed> = None;
    for turn in 0..TURNS {
        let angle = -0.1 * f32::from(turn);
        let bones = [Mat4::IDENTITY, Mat4::from_rotation_z(angle)];
        let start = Instant::now();
        let posed = limb.pose(Mat4::from_translation(Vec3::Y * 0.24), &bones);
        let took = start.elapsed().as_secs_f32() * 1e3;
        let posed = posed.ok_or("no limb")?;
        let posed = match &before {
            Some(before) => posed.after(before, 1.0 / 24.0),
            None => posed,
        };
        let at = posed.at(palm).ok_or("no palm")?;
        writeln!(
            out,
            "limb bent {angle:.1}: palm at {:.3}, moves {:.2} m/s, posed in {took:.3} ms",
            at.at,
            at.moves.length()
        )?;
        report(&mut out, "  limb on leaf", [&posed, &hung])?;
        before = Some(posed);
    }
    let hill = |at: Vec2| Some(0.2 * Vec2::from_angle(at.x * 1.5).y + 0.05 * at.y * at.y);
    let moss = Coat {
        length: 0.05,
        lean: 0.2,
        ..Coat::default()
    };
    let ground = Touchable::heights(hill, Vec2::splat(-4.0), Vec2::splat(4.0), 0.1);
    let ground = ground.with_coat(&moss, &[]);
    let ground = ground.pose(Mat4::IDENTITY, &[]).ok_or("no ground")?;
    let post = Touchable::hull(&[Vec3::Y * 0.4, Vec3::Y * -0.4], &[[0, 1, 1]], 0.15);
    for high in [0.9, 0.7, 0.6, 0.5] {
        let place = Mat4::from_translation(Vec3::Y * high) * Mat4::from_rotation_x(0.4);
        let posed = post.pose(place, &[]).ok_or("no post")?;
        writeln!(out, "post at {high:.1} m")?;
        report(&mut out, "  post on moss", [&posed, &ground])?;
    }
    Ok(())
}
