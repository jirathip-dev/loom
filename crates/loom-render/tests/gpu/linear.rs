use crate::modules::{SIZE, two_draws};
use crate::stage;
use loom_render::{Gpu, GpuError};

fn encoded(light: f32) -> f32 {
    let share = if light <= 0.003_130_8 {
        light * 12.92
    } else {
        1.055 * light.powf(1.0 / 2.4) - 0.055
    };
    share * 255.0
}

#[test]
fn a_linear_image_is_the_shown_one_in_finer_steps_at_any_scale() {
    let Some(mut shown) = stage::gpu(SIZE) else {
        return;
    };
    let mut linear = Gpu::offscreen_linear(SIZE).unwrap();
    linear.set(&shown.settings());
    for scale in [1.0, 0.5] {
        for gpu in [&mut shown, &mut linear] {
            gpu.render_scale(scale);
            gpu.cut();
            let scene = two_draws(gpu);
            gpu.render(&scene).unwrap();
        }
        let bytes = shown.pixels().unwrap();
        let light = linear.linear().unwrap();
        assert_eq!(bytes.len(), light.len() * 4);
        let pairs = bytes.chunks(4).zip(&light);
        let apart = pairs.flat_map(|(bytes, light)| {
            let parts = bytes.iter().zip(light);
            parts.map(|(byte, light)| (f32::from(*byte) - encoded(*light)).abs())
        });
        let apart: Vec<f32> = apart.collect();
        let far = apart.iter().filter(|by| **by > 1.5).count();
        assert!(far * 100 < apart.len(), "{far} values at {scale}");
    }
}

#[test]
fn an_image_is_read_in_the_way_it_was_drawn() {
    let Some(mut shown) = stage::gpu(SIZE) else {
        return;
    };
    let mut linear = Gpu::offscreen_linear(SIZE).unwrap();
    assert!(matches!(shown.linear(), Err(GpuError::Readback(_))));
    assert!(matches!(linear.pixels(), Err(GpuError::Readback(_))));
}
