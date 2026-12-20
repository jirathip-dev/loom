use glam::Vec3;

use crate::scene::{sanitize_shadow_range, sanitize_time};
use crate::{Atmosphere, Hemisphere, Material, PbrSurface, PointLight, Stylised, TextureId, Water};

#[kani::proof]
fn pbr_and_water_uniforms_clamped_and_nan_free() {
    let material = Material {
        colour: [kani::any(), kani::any(), kani::any()],
        sheen: [kani::any(), kani::any(), kani::any()],
        roughness: kani::any(),
        fuzz: kani::any(),
        fibre: TextureId(0),
        stylised: Stylised::default(),
    };
    let m_words = material.uniform();
    assert_eq!(m_words[24..], [0; 8]);

    let has_hemi: bool = kani::any();
    let surface = PbrSurface {
        colour: [kani::any(), kani::any(), kani::any()],
        roughness: kani::any(),
        metallic: kani::any(),
        emissive: [kani::any(), kani::any(), kani::any()],
        texture: TextureId(0),
        world_tiles: kani::any(),
        bump: kani::any(),
        hemisphere: has_hemi.then(|| Hemisphere {
            warm: [kani::any(), kani::any(), kani::any()],
            cool: [kani::any(), kani::any(), kani::any()],
        }),
    };
    let s_words = surface.uniform();
    for &word in &s_words[..20] {
        let v = f32::from_bits(word);
        assert!(v.is_finite() && v >= 0.0);
    }
    for &word in &s_words[24..] {
        let v = f32::from_bits(word);
        assert!(v.is_finite() && v >= 0.0);
    }
    assert!((0.0..=1.0).contains(&f32::from_bits(s_words[3])));
    assert!((0.0..=1.0).contains(&f32::from_bits(s_words[27])));
    assert!((0.0..=1.0).contains(&f32::from_bits(s_words[29])));
    assert_eq!(s_words[20], if has_hemi { 34 } else { 32 });
    assert_eq!(s_words[21..24], [0, 0, 0]);

    let water = Water {
        shallow: [kani::any(), kani::any(), kani::any()],
        deep: [kani::any(), kani::any(), kani::any()],
        foam: [kani::any(), kani::any(), kani::any()],
        wave_scale: kani::any(),
        wave_speed: kani::any(),
        clarity: kani::any(),
    };
    let w_words = water.uniform();
    for &word in &w_words[..20] {
        let v = f32::from_bits(word);
        assert!(v.is_finite() && v >= 0.0);
    }
    for &word in &w_words[24..] {
        let v = f32::from_bits(word);
        assert!(v.is_finite() && v >= 0.0);
    }
    assert!((0.0..=1.0).contains(&f32::from_bits(w_words[19])));
    assert_eq!(w_words[20], 16);
    assert_eq!(w_words[21..24], [0, 0, 0]);

    let raw_light = PointLight {
        position: Vec3::new(kani::any(), kani::any(), kani::any()),
        colour: [kani::any(), kani::any(), kani::any()],
        radius: kani::any(),
    };
    if let Some(light) = raw_light.sanitized() {
        assert!(raw_light.position.is_finite());
        assert!(light.position.is_finite());
        assert!(light.radius.is_finite() && light.radius > 0.0);
        for c in light.colour {
            assert!(c.is_finite() && c >= 0.0);
        }
        assert!(light.colour.iter().any(|&c| c > 0.0));
    } else if raw_light.position.is_finite() {
        assert!(
            !raw_light.radius.is_finite()
                || raw_light.radius <= 0.0
                || raw_light.colour.iter().all(|&c| !c.is_finite() || c <= 0.0)
        );
    }

    let atmo = Atmosphere {
        horizon: [kani::any(), kani::any(), kani::any()],
        fog_density: kani::any(),
        fog_start: kani::any(),
        fog_height_falloff: kani::any(),
        sun_glow: kani::any(),
        cloud_cover: kani::any(),
    }
    .sanitized();
    for c in atmo.horizon {
        assert!(c.is_finite() && c >= 0.0);
    }
    assert!(atmo.fog_density.is_finite() && atmo.fog_density >= 0.0);
    assert!(atmo.fog_start.is_finite() && atmo.fog_start >= 0.0);
    assert!(atmo.fog_height_falloff.is_finite() && atmo.fog_height_falloff >= 0.0);
    assert!(atmo.sun_glow.is_finite() && atmo.sun_glow >= 0.0);
    assert!(atmo.cloud_cover.is_finite() && (0.0..=1.0).contains(&atmo.cloud_cover));

    let reach = sanitize_shadow_range(kani::any());
    assert!(reach.is_finite() && (12.0..=2_000.0).contains(&reach));
    let bias_scale = reach / crate::scene::DEFAULT_SHADOW_RANGE;
    assert!(bias_scale.is_finite() && (0.1..=17.0).contains(&bias_scale));

    let time = sanitize_time(kani::any());
    assert!(time.is_finite() && (0.0..4096.0).contains(&time));
}
