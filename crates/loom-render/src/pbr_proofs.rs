use glam::Vec3;

use crate::material::SurfaceUniform;
use crate::scene::{sanitize_shadow_range, sanitize_time};
use crate::{Atmosphere, Cel, Flesh, Hair, Material, PbrSurface, PointLight, Water};

fn unit(value: f32) -> bool {
    (0.0..=1.0).contains(&value)
}

fn clean(words: [u32; 32], terms: u32) -> SurfaceUniform {
    let surface: SurfaceUniform = bytemuck::cast(words);
    let rows = [
        surface.colour_roughness,
        surface.sheen_fuzz,
        surface.warm_wrap,
        surface.cool_tiles,
        surface.rim,
        surface.deep,
        surface.foam,
    ];
    for value in rows.as_flattened() {
        assert!(value.is_finite() && *value >= 0.0);
    }
    assert_eq!(surface.terms, [terms, 0, 0, 0]);
    surface
}

#[kani::proof]
fn skin_and_hair_uniforms_clamped_and_nan_free() {
    let skin = clean(kani::any::<Flesh>().uniform(), 64);
    assert!(unit(skin.colour_roughness[3]) && unit(skin.sheen_fuzz[3]) && unit(skin.warm_wrap[3]));
    assert!(skin.sheen_fuzz.iter().all(|way| *way <= 1.5));
    let hair = clean(kani::any::<Hair>().uniform(), 128);
    assert!(unit(hair.colour_roughness[3]));
}

#[kani::proof]
fn cel_uniforms_clamped_and_nan_free() {
    let cel = clean(kani::any::<Cel>().uniform(), 256);
    assert!(unit(cel.colour_roughness[3]) && unit(cel.warm_wrap[1]));
    assert!(cel.sheen_fuzz.into_iter().all(unit));
}

#[kani::proof]
fn pbr_and_water_uniforms_clamped_and_nan_free() {
    assert_eq!(kani::any::<Material>().uniform()[24..], [0; 8]);

    let surface: PbrSurface = kani::any();
    let terms = if surface.hemisphere.is_some() { 34 } else { 32 };
    let surface = clean(surface.uniform(), terms);
    assert!(unit(surface.colour_roughness[3]));
    assert!(unit(surface.deep[3]) && unit(surface.foam[1]));

    let water = clean(kani::any::<Water>().uniform(), 16);
    assert!(unit(water.rim[3]));

    let raw_light = PointLight {
        position: Vec3::new(kani::any(), kani::any(), kani::any()),
        colour: kani::any(),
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

    let atmo = kani::any::<Atmosphere>().sanitized();
    for c in atmo.horizon {
        assert!(c.is_finite() && c >= 0.0);
    }
    assert!(atmo.fog_density.is_finite() && atmo.fog_density >= 0.0);
    assert!(atmo.fog_start.is_finite() && atmo.fog_start >= 0.0);
    assert!(atmo.fog_height_falloff.is_finite() && atmo.fog_height_falloff >= 0.0);
    assert!(atmo.sun_glow.is_finite() && atmo.sun_glow >= 0.0);
    assert!(atmo.cloud_cover.is_finite() && unit(atmo.cloud_cover));

    let reach = sanitize_shadow_range(kani::any());
    assert!(reach.is_finite() && (12.0..=2_000.0).contains(&reach));
    let bias_scale = reach / crate::scene::DEFAULT_SHADOW_RANGE;
    assert!(bias_scale.is_finite() && (0.1..=17.0).contains(&bias_scale));

    let time = sanitize_time(kani::any());
    assert!(time.is_finite() && (0.0..4096.0).contains(&time));
}
