use crate::effects::tests::scene;
use crate::recipe::{DEPTH, HDR, read_texture};
use crate::{Attach, Device, Look, Module, Settle, SmoothEdges, TargetSpec};

const GREY: [u16; 4] = [0x3800, 0x3800, 0x3800, 0x3c00];
const NAN: u16 = 0x7e00;
const BAD: [[u16; 4]; 3] = [[NAN; 4], [0x7c00, 0, 0, 0x3c00], [0, 0, 0, NAN]];

#[test]
fn bug_251_a_pixel_that_is_not_finite_is_gone_in_the_next_frame() {
    let mut device = match Device::offscreen((16, 16)) {
        Err(why) if std::env::var("LOOM_GPU").as_deref() != Ok("required") => {
            return eprintln!("GPU test skipped: {why}");
        }
        opened => opened.unwrap(),
    };
    let [hdr, share, depth] = [("hdr", HDR), ("share", HDR), ("depth", DEPTH)]
        .map(|(label, format)| device.target(TargetSpec::screen(label, format)));
    let mut settle = Settle::new(&mut device, hdr, depth, share);
    let [[history, _], ..] = settle.kept;
    let mut scene = scene();
    scene.look(Look {
        edges: Some(SmoothEdges::default()),
        ..Look::default()
    });
    let mut settled = |lit: &[[u16; 4]], past: Option<&[[u16; 4]]>| {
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
    };
    let grey = [GREY; 256];
    let near = |texel: &[u16; 4]| texel.iter().zip(GREY).all(|(a, b)| a.abs_diff(b) <= 2);
    settled(&grey, None);
    for bad in BAD {
        let mut one = grey;
        [one[0], one[136]] = [bad; 2];
        for (what, lit, past) in [
            ("in the history", &grey, Some(&one[..])),
            ("a frame after", &grey, None),
            ("in the frame", &one, None),
            ("a frame after that", &grey, None),
        ] {
            let image = settled(lit, past);
            assert!(image.iter().all(near), "{bad:04x?} {what}: {image:04x?}");
        }
        let none = settled(&[bad; 256], None);
        assert!(none.iter().all(|texel| *texel == [0; 4]), "{none:04x?}");
        let mut after = settled(&grey, None).into_iter().flatten();
        assert!(after.all(|half| half & 0x7c00 < 0x7c00), "{bad:04x?}");
        let mut edge = grey;
        edge[137] = [0, 0, 0, 0x3c00];
        let mut past = edge;
        past[136] = bad;
        let image = settled(&edge, Some(&past));
        assert!(near(&image[136]), "{bad:04x?} by an edge: {image:04x?}");
        settled(&grey, Some(&grey));
    }
}
