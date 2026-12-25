use super::{Hud, text_color_mode};
use crate::{Fonts, Laid, Rgba, Screen, TextStyle, Theme, Ui, UiError, layout, pad};
use glyphon::ColorMode;
use loom_render::recipe::{extent, read_texture};
use loom_render::wgpu;
use loom_render::{Device, Eye, GpuError, Light, Mat4, Module, Scene, TargetSpec, Vec3};
use taffy::prelude::{AlignItems, Style};

const SCREEN: Screen = Screen {
    size: (320, 180),
    scale: 1.0,
};
const TEST_FONT: &[u8] = include_bytes!("../../tests/fixtures/block.ttf");

fn test_fonts() -> Fonts {
    Fonts::new([TEST_FONT.to_vec()])
}

fn scene() -> Scene {
    Scene::new(
        Eye {
            view: Mat4::IDENTITY,
            proj: Mat4::IDENTITY,
        },
        Light {
            towards: Vec3::Y,
            colour: [1.0; 3],
        },
        [0.0; 3],
        [0.0; 3],
    )
}

fn required(e: &GpuError) {
    let must = std::env::var("LOOM_GPU").is_ok_and(|gpu| gpu == "required");
    assert!(!must, "LOOM_GPU=required, but: {e}");
    eprintln!("GPU test skipped: {e}; set LOOM_GPU=required to fail instead");
}

fn cards(cards: u8, text: Option<TextStyle>) -> Laid {
    let mut ui = Ui::new(Theme::cozy(), Style::default());
    for _ in 0..cards {
        ui.card(ui.root(), Style::default());
    }
    let tip = ui.tooltip([10.0, 10.0], "tip");
    if let Some(text) = text {
        ui.styled_text(tip, "M", text);
    }
    layout(ui, &mut test_fonts(), SCREEN).unwrap()
}

fn passes(device: &mut Device, hud: &mut Hud) -> usize {
    let mut frame = device.frame(&scene()).unwrap().unwrap();
    hud.record(&mut frame);
    frame.submit().unwrap();
    device.recorded().len()
}

#[test]
fn a_failed_prepare_midway_leaves_record_safe_and_the_quads_only_grow() {
    let mut device = Device::recording(SCREEN.size).unwrap();
    let mut hud = Hud::new(&device);
    let quads = |hud: &mut Hud, laid: &Laid| {
        hud.prepare(&device, &mut test_fonts(), laid)?;
        Ok::<_, UiError>(hud.quads.clone().unwrap())
    };
    let small = quads(&mut hud, &cards(1, None)).unwrap();
    assert_eq!(quads(&mut hud, &cards(1, None)), Ok(small.clone()));
    let huge = TextStyle {
        size: 20_000.0,
        line: 20_000.0,
        colour: Rgba::CLEAR,
    };
    let failed = quads(&mut hud, &cards(1, Some(huge)));
    assert!(matches!(failed, Err(UiError::Text(_))), "{failed:?}");
    assert_eq!(hud.drawn, 0);
    let large = quads(&mut hud, &cards(6, None)).unwrap();
    assert_ne!(large, small, "grown");
    assert_eq!(quads(&mut hud, &cards(1, None)), Ok(large), "kept");
    assert_eq!(passes(&mut device, &mut hud), 1);
    let failed = hud.prepare(&device, &mut test_fonts(), &cards(1, Some(huge)));
    assert!(failed.is_err());
    assert_eq!(passes(&mut device, &mut hud), 0);
}

#[test]
fn text_color_mode_matches_the_target_format() {
    use wgpu::TextureFormat::{Bgra8Unorm, Bgra8UnormSrgb, Rgba8Unorm, Rgba8UnormSrgb};
    let accurate = [Rgba8UnormSrgb, Bgra8UnormSrgb].map(text_color_mode);
    assert_eq!(accurate, [ColorMode::Accurate; 2]);
    assert_eq!(
        [Rgba8Unorm, Bgra8Unorm].map(text_color_mode),
        [ColorMode::Web; 2]
    );
}

fn render_text_to_target(
    device: &Device,
    hud: &Hud,
    size: (u32, u32),
    format: wgpu::TextureFormat,
) -> Vec<u8> {
    let (gpu, queue) = (device.wgpu(), device.queue());
    let tex = gpu.create_texture(&wgpu::TextureDescriptor {
        label: Some("non-srgb target"),
        size: extent(size),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = gpu.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("hud text"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        hud.layers[0]
            .text
            .render(&hud.atlas, &hud.viewport, &mut pass)
            .unwrap();
    }
    queue.submit([encoder.finish()]);
    read_texture(gpu, queue, &tex).unwrap()
}

#[test]
fn non_srgb_target_renders_text_in_web_color_mode() {
    let size = (128, 64);
    let mut device = match Device::offscreen(size) {
        Ok(device) => device,
        Err(e) => return required(&e),
    };
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let target = device.target(TargetSpec::screen("non-srgb", format));
    let mut hud = Hud::for_target(&device, target);
    let mut fonts = test_fonts();
    let colour = Rgba::rgb(128, 200, 60);
    let mut ui = Ui::new(
        Theme::cozy(),
        Style {
            padding: pad(10.0, 10.0),
            align_items: AlignItems::START,
            ..Style::default()
        },
    );
    ui.styled_text(
        ui.root(),
        "MM",
        TextStyle {
            size: 40.0,
            line: 40.0,
            colour,
        },
    );
    let laid = layout(ui, &mut fonts, Screen { size, scale: 1.0 }).unwrap();
    hud.prepare(&device, &mut fonts, &laid).unwrap();
    let image = render_text_to_target(&device, &hud, size, format);
    let pixels = image.as_chunks::<4>().0.iter();
    let solid: Vec<_> = pixels.filter(|px| px[3] == 255).collect();
    assert_ne!(solid.len(), 0, "no solid glyph pixels");
    let near = |px: &[u8; 4]| px.iter().zip(colour.0).all(|(a, b)| a.abs_diff(b) <= 2);
    assert!(solid.iter().all(|px| near(px)), "{:?}", solid[0]);
}

#[test]
fn text_is_placed_in_physical_pixels() {
    let screen = Screen {
        size: (320, 180),
        scale: 2.0,
    };
    let mut fonts = test_fonts();
    let root = Style {
        padding: pad(12.0, 9.0),
        ..Style::default()
    };
    let mut ui = Ui::new(Theme::cozy(), root);
    ui.text(ui.root(), "Sow");
    let laid = layout(ui, &mut fonts, screen).unwrap();
    let area = super::text_area(&laid.texts[0], &laid);
    assert_eq!((area.left, area.top, area.scale), (24.0, 18.0, 1.0));
    let bounds = area.bounds;
    assert_eq!(
        (bounds.left, bounds.top, bounds.right, bounds.bottom),
        (0, 0, 320, 180)
    );
}

#[test]
fn the_last_records_error_is_there_to_read_until_the_next() {
    let mut device = Device::recording((8, 8)).unwrap();
    let mut hud = Hud::new(&device);
    assert_eq!(hud.render_error(), None);
    let failed = UiError::Text("no room".to_owned());
    hud.render_error = Some(failed.clone());
    assert_eq!(hud.render_error(), Some(&failed));
    let mut frame = device.frame(&scene()).unwrap().unwrap();
    hud.record(&mut frame);
    assert_eq!(hud.render_error(), None);
}

#[test]
fn a_skin_may_be_as_large_as_a_texture_and_no_larger() {
    let device = Device::recording((8, 8)).unwrap();
    let mut hud = Hud::new(&device);
    let most = device.wgpu().limits().max_texture_dimension_2d;
    let mut taken = |size: (u32, u32)| {
        let bytes = usize::try_from(size.0 * size.1 * 4).unwrap();
        hud.skin(&device, &vec![9; bytes], size)
    };
    assert_eq!(taken((most, 1)), Ok(()));
    assert_eq!(taken((1, most)), Ok(()));
    for (w, h) in [(most + 1, 1), (1, most + 1)] {
        let told = format!("skin size {w}x{h} exceeds max texture size {most}");
        assert_eq!(taken((w, h)), Err(UiError::Skin(told)));
    }
}
