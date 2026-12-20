use glam::{Mat4, Vec3};

use crate::material::{fuzzed_shade, hemisphere_blend, rim_term, wrap_diffuse};
use crate::scene::{BLINK_REACH, posed_vertex};
use crate::sdf::dispatch_groups;
use crate::{Hemisphere, Instance, Material, Rim, Stylised, TextureId, Triplanar};

fn any_bounded(limit: f32) -> f32 {
    let v: f32 = kani::any();
    kani::assume(v.is_finite() && (-limit..=limit).contains(&v));
    v
}

#[kani::proof]
fn material_uniform_clamped_and_nan_free() {
    let has_wrap: bool = kani::any();
    let has_hemi: bool = kani::any();
    let has_rim: bool = kani::any();
    let has_tri: bool = kani::any();

    let material = Material {
        colour: [kani::any(), kani::any(), kani::any()],
        sheen: [kani::any(), kani::any(), kani::any()],
        roughness: kani::any(),
        fuzz: kani::any(),
        fibre: TextureId(0),
        stylised: Stylised {
            wrap: has_wrap.then(kani::any),
            hemisphere: has_hemi.then(|| Hemisphere {
                warm: [kani::any(), kani::any(), kani::any()],
                cool: [kani::any(), kani::any(), kani::any()],
            }),
            rim: has_rim.then(|| Rim {
                colour: [kani::any(), kani::any(), kani::any()],
                strength: kani::any(),
            }),
            triplanar: has_tri.then(|| Triplanar { tiles: kani::any() }),
        },
    };

    let words = material.uniform();
    for word in &words[..20] {
        assert!(f32::from_bits(*word).is_finite());
    }
    let roughness = f32::from_bits(words[3]);
    let fuzz = f32::from_bits(words[7]);
    let wrap = f32::from_bits(words[11]);
    let tiles = f32::from_bits(words[15]);
    let strength = f32::from_bits(words[19]);
    assert!((0.0..=1.0).contains(&roughness));
    assert!((0.0..=1.0).contains(&fuzz));
    assert!(wrap >= 0.0);
    assert!(tiles >= 0.0);
    assert!(strength >= 0.0);

    let terms = words[20];
    assert!(terms <= 15);
    assert_eq!((terms & 1) != 0, has_wrap);
    assert_eq!((terms & 2) != 0, has_hemi);
    assert_eq!((terms & 4) != 0, has_rim);
    assert_eq!((terms & 8) != 0, has_tri);
    assert_eq!(words[21], 0);
    assert_eq!(words[22], 0);
    assert_eq!(words[23], 0);
}

#[kani::proof]
fn stylised_lighting_terms_bounded_and_nan_free() {
    let n_l: f32 = kani::any();
    let wrap: f32 = kani::any();
    let wd = wrap_diffuse(n_l, wrap);
    assert!(wd.is_finite());
    assert!((0.0..=1.0).contains(&wd));

    let n_y: f32 = kani::any();
    let hemi = hemisphere_blend(n_y);
    assert!(hemi.is_finite());
    assert!((0.0..=1.0).contains(&hemi));

    let n_v: f32 = kani::any();
    let r = rim_term(n_v);
    assert!(r.is_finite());
    assert!((0.0..=1.0).contains(&r));

    let fuzz: f32 = kani::any();
    let fz = fuzzed_shade(fuzz);
    assert!(fz.is_finite());
    assert!((0.93..=1.050_001).contains(&fz));
}

#[kani::proof]
fn instance_sway_and_blink_clamped_and_nan_free() {
    let raw = Instance {
        place: Mat4::IDENTITY,
        tint: [kani::any(), kani::any(), kani::any(), kani::any()],
        wobble: kani::any(),
        sway: kani::any(),
        blink: kani::any(),
        pad: kani::any(),
    };
    let clean = raw.sanitized();
    for channel in clean.tint {
        assert!(channel.is_finite());
    }
    assert!(clean.wobble.is_finite());
    assert!(clean.sway.is_finite());
    assert!(clean.blink.is_finite() && (0.0..=1.0).contains(&clean.blink));
    assert_eq!(clean.pad, 0.0);

    let at = Vec3::new(any_bounded(10.0), any_bounded(10.0), any_bounded(10.0));
    let normal = Vec3::new(any_bounded(1.0), any_bounded(1.0), any_bounded(1.0));
    let still: f32 = kani::any();
    let sin_wobble: f32 = kani::any();
    let bounded_inst = Instance {
        sway: any_bounded(10.0),
        blink: kani::any(),
        ..Instance::new(Mat4::IDENTITY, [1.0; 4])
    };
    let out = posed_vertex(at, normal, still, sin_wobble, bounded_inst);
    assert!(out.is_finite());

    let still_inst = Instance::new(Mat4::IDENTITY, [1.0; 4]);
    assert_eq!(posed_vertex(at, normal, still, sin_wobble, still_inst), at);

    let blink_only = Instance {
        blink: kani::any(),
        ..Instance::new(Mat4::IDENTITY, [1.0; 4])
    };
    let blinked = posed_vertex(at, normal, 1.0, 0.0, blink_only);
    assert_eq!(blinked, at);

    let blinked_any = posed_vertex(at, Vec3::Y, still, 0.0, blink_only);
    assert!(at.y - blinked_any.y >= 0.0);
    assert!(at.y - blinked_any.y <= BLINK_REACH + 1e-5);
}

#[kani::proof]
fn sdf_dispatch_covers_every_lattice_point() {
    let count: u32 = kani::any();
    kani::assume(count > 0);
    let (gx, gy) = dispatch_groups(count);
    assert!(gx >= 1 && gx <= 32_768);
    assert!(gy >= 1);
    let threads = u64::from(gx) * u64::from(gy) * 64;
    assert!(threads >= u64::from(count));
}
