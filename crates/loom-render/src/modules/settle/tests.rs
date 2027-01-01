use crate::effects::tests::{drawing, scene};
use crate::recipe::{DEPTH, HDR, read_texture};
use crate::{Attach, Look, Module, Settle, SmoothEdges, TargetSpec};
use glam::{Mat4, Vec3};

const GREY: [u16; 4] = [0x3800, 0x3800, 0x3800, 0x3c00];
const NAN: u16 = 0x7e00;
const BAD: [[u16; 4]; 3] = [[NAN; 4], [0x7c00, 0, 0, 0x3c00], [0, 0, 0, NAN]];

type Texels = [[u16; 4]];
type Settled = Box<dyn FnMut(f32, &Texels, Option<&Texels>) -> Vec<[u16; 4]>>;

fn settling(size: (u32, u32), source: &str) -> Option<Settled> {
    let mut device = drawing(size)?;
    let reads = [("hdr", HDR), ("share", HDR), ("depth", DEPTH)]
        .map(|(label, format)| device.target(TargetSpec::screen(label, format)));
    let mut settle = Settle::of(&mut device, source, reads);
    let [hdr, _, depth] = reads;
    let [[history, _], ..] = settle.kept;
    let mut scene = scene();
    scene.look(Look {
        edges: Some(SmoothEdges::default()),
        ..Look::default()
    });
    Some(Box::new(move |aside, lit, past| {
        scene.eye.view = Mat4::from_translation(Vec3::X * aside);
        let mut frame = device.frame(&scene).unwrap().unwrap();
        frame.write(hdr, bytemuck::cast_slice(lit));
        if let Some(past) = past {
            frame.write(history, bytemuck::cast_slice(past));
        }
        drop(frame.pass("clear", None, Some(Attach::clear(depth))));
        settle.record(&mut frame);
        let image = frame.view(hdr).texture().clone();
        frame.submit_ahead().unwrap();
        let bytes = read_texture(device.wgpu(), device.queue(), &image).unwrap();
        bytemuck::pod_collect_to_vec::<u8, [u16; 4]>(&bytes)
    }))
}

#[test]
fn bug_251_a_pixel_that_is_not_finite_is_gone_in_the_next_frame() {
    let Some(mut settled) = settling((16, 16), Settle::SOURCE) else {
        return;
    };
    let grey = [GREY; 256];
    let near = |texel: &[u16; 4]| texel.iter().zip(GREY).all(|(a, b)| a.abs_diff(b) <= 2);
    settled(0.0, &grey, None);
    for bad in BAD {
        let mut one = grey;
        [one[0], one[136]] = [bad; 2];
        for (what, lit, past) in [
            ("in the history", &grey, Some(&one[..])),
            ("a frame after", &grey, None),
            ("in the frame", &one, None),
            ("a frame after that", &grey, None),
        ] {
            let image = settled(0.0, lit, past);
            assert!(image.iter().all(near), "{bad:04x?} {what}: {image:04x?}");
        }
        let none = settled(0.0, &[bad; 256], None);
        assert!(none.iter().all(|texel| *texel == [0; 4]), "{none:04x?}");
        let mut after = settled(0.0, &grey, None).into_iter().flatten();
        assert!(after.all(|half| half & 0x7c00 < 0x7c00), "{bad:04x?}");
        let mut edge = grey;
        edge[137] = [0, 0, 0, 0x3c00];
        let mut past = edge;
        past[136] = bad;
        let image = settled(0.0, &edge, Some(&past));
        assert!(near(&image[136]), "{bad:04x?} by an edge: {image:04x?}");
        settled(0.0, &grey, Some(&grey));
    }
}

#[test]
fn a_history_of_the_frame_s_own_size_is_read_to_the_last_bit_as_if_there_were_no_other() {
    let alone = Settle::SOURCE.replace("textureDimensions(history)", "size");
    let both = [Settle::SOURCE, &alone].map(|source| settling((128, 128), source));
    let [Some(mut now), Some(mut before)] = both else {
        return;
    };
    let noise = |at: u16| [0, 1, 2, 3].map(|of| 0x3400 + (at ^ of).wrapping_mul(7919) % 2048);
    let lit: Vec<_> = (0..16_384).map(noise).collect();
    for aside in (0..8_u8).map(|frame| f32::from(frame) * 0.0037) {
        assert!(
            now(aside, &lit, None) == before(aside, &lit, None),
            "{aside}"
        );
    }
}
