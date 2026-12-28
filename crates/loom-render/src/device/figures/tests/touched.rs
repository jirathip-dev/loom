use glam::{Mat4, Vec3};

use super::combed::{SHAPE, fibres, opened, root};
use super::vertex;
use crate::{Coat, Instance, Level, Root, Skin, Touchable, Vertex, touch};

const CORNERS: [[f32; 3]; 3] = [[0.0; 3], [2.0, 0.0, 0.0], [2.0, 0.0, -2.0]];
const HIGH: f32 = 5.0;

fn told(thing: &Touchable, place: Mat4, palette: &[Mat4]) -> f32 {
    let posed = thing.pose(place, palette).unwrap();
    let corners = [0, 1, 1].map(|joint: usize| palette.get(joint).copied().unwrap_or_default());
    let ends = corners.iter().zip(CORNERS);
    let middle = ends.map(|(bone, at)| (place * *bone).transform_point3(at.into()));
    let over = middle.sum::<Vec3>() / 3.0 + Vec3::Y * HIGH;
    let point = Touchable::hull(&[over], &[[0, 0, 0]], 0.0);
    let point = point.pose(Mat4::IDENTITY, &[]).unwrap();
    let met = touch(&point, &posed, f32::INFINITY, Level::Exact).unwrap();
    met.skin.gap - met.tips.unwrap().gap
}

#[test]
fn touch_tells_the_tips_as_high_as_the_fibres_are_drawn() {
    let Some(mut device) = opened() else { return };
    let vertices = CORNERS.map(|at| Vertex {
        normal: [0.0, 1.0, 0.0],
        ..vertex(at)
    });
    let skins = [0, 1, 1].map(Skin::rigid);
    let mesh = device.skinned_mesh(&vertices, &skins, &[0, 1, 2]);
    let spread = (0..40_u8).flat_map(|i| (0..40_u8 - i).map(move |j| [i, j]));
    let roots: Vec<Root> = spread
        .map(|share| Root {
            share: share.map(|part| (f32::from(part) + 0.25) / 40.0),
            ..root([0, 1, 2])
        })
        .collect();
    let apart = Mat4::from_translation(Vec3::X * 6.0);
    let large = |by: Vec3| Mat4::from_scale(by);
    let still = Mat4::IDENTITY;
    let poses = [
        ("still", still, [still; 2], 1.0),
        ("pulled one way", still, [still, apart], 1.2),
        ("large", large(Vec3::splat(2.0)), [still; 2], 2.0),
        (
            "large and pulled",
            large(Vec3::splat(2.0)),
            [still, apart],
            2.4,
        ),
        ("a large bone", still, [large(Vec3::splat(2.0)); 2], 2.0),
        ("long", large(Vec3::new(8.0, 1.0, 1.0)), [still; 2], 2.4),
    ];
    for (lean, wool) in [(0.6, 0.0), (0.0, 0.0), (0.6, 0.04), (0.6, 0.4), (1.0, 1.2)] {
        let coat = Coat {
            length: 0.2,
            lean,
            wool,
            ..SHAPE
        };
        let thing = Touchable::skinned(&vertices, &skins, &[0, 1, 2]).with_coat(&coat, &[]);
        let mut combed = |place, palette: &[Mat4]| {
            let at = Instance::new(place, [1.0; 4]);
            let drawn = fibres(&mut device, &coat, mesh, &roots, at, palette);
            let tops = drawn.iter().map(|fibre| {
                let line = fibre.line.iter().map(|at| at.y);
                line.fold(0.0, f32::max) / fibre.long
            });
            let count = f32::from(u16::try_from(drawn.len()).unwrap());
            let long = drawn.iter().map(|fibre| fibre.long).sum::<f32>();
            (tops.sum::<f32>() / count, long)
        };
        let (_, short) = combed(still, &[still; 2]);
        for (name, place, palette, grown) in poses {
            let (top, long) = combed(place, &palette);
            let drawn = coat.length * top * long / short;
            let told = told(&thing, place, &palette);
            let what = format!("{name}, lean {lean}, wool {wool}: {told} told, {drawn} drawn");
            assert!((told / drawn - 1.0).abs() < 0.03, "{what}");
            assert!((long / short / grown - 1.0).abs() < 0.01, "{what}");
        }
    }
}
