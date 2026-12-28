use crate::take::{Decal, Dome, Haze, Lamp, Shafts, Sky, Studio, Sun, Weather};
use loom_render::{Device, GpuError, Handout, LampShadows, MAX_LAMP_SHADOWS, SceneUniform, Vec3};
use std::f32::consts::PI;

const SUN_HALF: f32 = 0.01;
const LAMP_RADIUS: f32 = 0.05;
const LEAST_REACH: f32 = 0.1;
const UPWARD_SHARE: f32 = 1.5;
const FLAT: (u32, u32) = (1, 1);
const DAY: (u32, u32) = (1024, 512);
const NIGHT: (u32, u32) = (4096, 2048);

fn three([x, y, z, _]: [f32; 4]) -> [f32; 3] {
    [x, y, z]
}

fn horizon(scene: &SceneUniform) -> [f32; 3] {
    let own = three(scene.horizon);
    if own.iter().any(|c| *c > 0.0) {
        own
    } else {
        three(scene.sky)
    }
}

fn wind(scene: &SceneUniform) -> f32 {
    let [.., speed] = scene.sky;
    speed
}

fn lamps(out: &Handout) -> Vec<Lamp> {
    let scene = &out.scene;
    let [.., many] = scene.light;
    let LampShadows { count, near } = out.lamp_shadows.unwrap_or(LampShadows {
        count: 0,
        ..LampShadows::default()
    });
    let cast = usize::try_from(count).map_or(MAX_LAMP_SHADOWS, |own| own.min(MAX_LAMP_SHADOWS));
    let lamps = scene.point_pos.iter().zip(&scene.point_col).zip(0_u8..);
    let lamps = lamps.take_while(|(_, nth)| f32::from(*nth) < many);
    let lamp = |((place, light), nth): ((&[f32; 4], &[f32; 4]), u8)| {
        let [x, y, z, reach] = *place;
        let reach = reach.max(LEAST_REACH);
        Lamp {
            at: [x, y, z],
            radius: LAMP_RADIUS,
            light: three(*light),
            reach,
            casts: usize::from(nth) < cast,
            clear: near.min(0.5 * reach),
        }
    };
    lamps.map(lamp).collect()
}

fn sky(device: &Device, scene: &SceneUniform) -> Result<Sky, GpuError> {
    let [night, ..] = scene.air;
    let varies = scene.fog.iter().any(|n| *n > 0.0);
    let size = match (night > 0.0, varies) {
        (true, _) => NIGHT,
        (false, true) => DAY,
        (false, false) => FLAT,
    };
    Ok(Sky {
        size: [size.0, size.1],
        texels: device.sky_around(scene, size)?,
    })
}

pub(super) fn studio(
    device: &Device,
    out: &Handout,
    decals: Vec<Decal>,
) -> Result<Studio, GpuError> {
    let scene = &out.scene;
    let [density, start, glow, _] = scene.fog;
    let [.., falloff] = scene.horizon;
    let [x, y, z, time] = scene.towards;
    let light = three(scene.light);
    let way = Vec3::new(x, y, z).normalize_or(Vec3::Y);
    let shines = light.iter().any(|c| *c > 0.0);
    let shafts = out.look.shafts.map(|own| Shafts {
        density: own.density,
        reach: own.reach,
    });
    let loom_render::Weather {
        rain, wet, lying, ..
    } = out.weather;
    Ok(Studio {
        dome: dome(out, way),
        sun: shines.then(|| Sun {
            towards: way.to_array(),
            light,
            half: SUN_HALF,
        }),
        lamps: lamps(out),
        haze: Haze {
            density,
            start,
            falloff,
            colour: horizon(scene),
            sun: glow,
        },
        shafts: shafts.unwrap_or_default(),
        weather: Weather { rain, wet, lying },
        wind: wind(scene),
        sky: Some(sky(device, scene)?),
        decals,
        time,
        ..Studio::default()
    })
}

fn dome(out: &Handout, sun: Vec3) -> Dome {
    let scene = &out.scene;
    let all = three(scene.ambient);
    let Some(own) = &out.look.environment else {
        return Dome {
            all,
            ..Dome::default()
        };
    };
    let sky = Vec3::from_array(three(scene.sky));
    let light = Vec3::from_array(three(scene.light)) * (sun.y.max(0.0) / PI);
    let share = UPWARD_SHARE * own.diffuse;
    Dome {
        all,
        glow: (sky * share).to_array(),
        glow_towards: [0.0, 1.0, 0.0],
        glow_power: 1.0,
        floor: (Vec3::from_array(own.ground) * (sky + light) * share).to_array(),
    }
}
