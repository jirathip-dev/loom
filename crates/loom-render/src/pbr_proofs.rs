use glam::Vec3;

use crate::material::SurfaceUniform;
use crate::scene::{sanitize_shadow_range, sanitize_time};
use crate::{Atmosphere, Hemisphere, Material, PbrSurface, PointLight, Stylised, TextureId, Water};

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
fn pbr_and_water_uniforms_clamped_and_nan_free() {
    let material = Material {
        colour: kani::any(),
        sheen: kani::any(),
        roughness: kani::any(),
        fuzz: kani::any(),
        fibre: TextureId(0),
        stylised: Stylised::default(),
    };
    assert_eq!(material.uniform()[24..], [0; 8]);

    let has_hemi: bool = kani::any();
    let surface = PbrSurface {
        colour: kani::any(),
        roughness: kani::any(),
        metallic: kani::any(),
        emissive: kani::any(),
        texture: TextureId(0),
        world_tiles: kani::any(),
        bump: kani::any(),
        hemisphere: has_hemi.then(|| Hemisphere {
            warm: kani::any(),
            cool: kani::any(),
        }),
    }
    .uniform();
    let surface = clean(surface, if has_hemi { 34 } else { 32 });
    assert!(unit(surface.colour_roughness[3]));
    assert!(unit(surface.deep[3]) && unit(surface.foam[1]));

    let water = Water {
        shallow: kani::any(),
        deep: kani::any(),
        foam: kani::any(),
        wave_scale: kani::any(),
        wave_speed: kani::any(),
        clarity: kani::any(),
    }
    .uniform();
    let water = clean(water, 16);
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

    let atmo = Atmosphere {
        horizon: kani::any(),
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
    assert!(atmo.cloud_cover.is_finite() && unit(atmo.cloud_cover));

    let reach = sanitize_shadow_range(kani::any());
    assert!(reach.is_finite() && (12.0..=2_000.0).contains(&reach));
    let bias_scale = reach / crate::scene::DEFAULT_SHADOW_RANGE;
    assert!(bias_scale.is_finite() && (0.1..=17.0).contains(&bias_scale));

    let time = sanitize_time(kani::any());
    assert!(time.is_finite() && (0.0..4096.0).contains(&time));
}
