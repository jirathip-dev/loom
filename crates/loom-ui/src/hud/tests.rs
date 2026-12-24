use super::{Hud, text_color_mode};
use crate::{Fonts, Rgba, Screen, TextStyle, Theme, Ui, UiError, layout, pad};
use glyphon::ColorMode;
use loom_render::recipe::{extent, read_texture};
use loom_render::wgpu;
use loom_render::{Device, Eye, GpuError, Light, Mat4, Module, Scene, TargetSpec, Vec3};
use taffy::prelude::{AlignItems, Size, Style, length};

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
    assert_ne!(
        std::env::var("LOOM_GPU").as_deref(),
        Ok("required"),
        "LOOM_GPU=required, but: {e}"
    );
    eprintln!("GPU test skipped: {e}; set LOOM_GPU=required to fail instead");
}

fn two_layer_ui(cards: usize) -> Ui {
    let mut ui = Ui::new(Theme::cozy(), Style::default());
    let root = ui.root();
    let box_style = Style {
        size: Size {
            width: length(40.0),
            height: length(20.0),
        },
        ..Style::default()
    };
    for _ in 0..cards {
        ui.card(root, box_style.clone());
    }
    ui.tooltip([10.0, 10.0], "tip");
    ui
}

#[test]
fn a_failed_prepare_midway_leaves_record_safe() {
    let screen = Screen {
        size: (320, 180),
        scale: 1.0,
    };
    let mut device = Device::recording(screen.size).unwrap();
    let mut hud = Hud::new(&device);
    let mut fonts = Fonts::new([]);

    let small = layout(two_layer_ui(1), &mut fonts, screen).unwrap();
    hud.prepare(&device, &mut fonts, &small).unwrap();
    let small_buf = hud.quads.clone();
    assert!(small_buf.is_some());
    hud.prepare(&device, &mut fonts, &small).unwrap();
    assert_eq!(hud.quads, small_buf, "reuses quad buffer across frames");
    let mut frame = device.frame(&scene()).unwrap().unwrap();
    hud.record(&mut frame);
    frame.submit().unwrap();
    assert_eq!(device.recorded().len(), 1);
    assert!(hud.render_error().is_none());

    let huge = TextStyle {
        size: 20_000.0,
        line: 20_000.0,
        colour: Rgba::rgb(0, 0, 0),
    };
    let mut full = two_layer_ui(1);
    let tip = full.tooltip([0.0, 0.0], "tip");
    full.styled_text(tip, "M", huge);
    let full = layout(full, &mut test_fonts(), screen).unwrap();
    let err = hud.prepare(&device, &mut test_fonts(), &full).unwrap_err();
    assert!(matches!(err, UiError::Text(_)), "{err:?}");
    assert_eq!(hud.drawn, 0);

    let mut frame = device.frame(&scene()).unwrap().unwrap();
    hud.record(&mut frame);
    frame.submit().unwrap();
    assert_eq!(device.recorded(), &[]);

    let bigger = layout(two_layer_ui(6), &mut fonts, screen).unwrap();
    hud.prepare(&device, &mut fonts, &bigger).unwrap();
    let big_buf = hud.quads.clone();
    assert_ne!(big_buf, small_buf, "grows quad buffer when needed");
    let mut frame = device.frame(&scene()).unwrap().unwrap();
    hud.record(&mut frame);
    frame.submit().unwrap();
    assert_eq!(device.recorded().len(), 1);

    hud.prepare(&device, &mut fonts, &small).unwrap();
    assert_eq!(
        hud.quads, big_buf,
        "keeps larger quad buffer for smaller frames"
    );
}

#[test]
fn text_color_mode_matches_the_target_format() {
    assert_eq!(
        text_color_mode(wgpu::TextureFormat::Rgba8UnormSrgb),
        ColorMode::Accurate
    );
    assert_eq!(
        text_color_mode(wgpu::TextureFormat::Bgra8UnormSrgb),
        ColorMode::Accurate
    );
    assert_eq!(
        text_color_mode(wgpu::TextureFormat::Rgba8Unorm),
        ColorMode::Web
    );
    assert_eq!(
        text_color_mode(wgpu::TextureFormat::Bgra8Unorm),
        ColorMode::Web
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
    let root = ui.root();
    ui.styled_text(
        root,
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
    let solid = image
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] == 255)
        .copied()
        .collect::<Vec<_>>();
    assert!(!solid.is_empty(), "expected solid glyph pixels");
    assert!(
        solid
            .iter()
            .all(|px| px.iter().zip(colour.0).all(|(a, b)| a.abs_diff(b) <= 2)),
        "non-sRGB target keeps straight sRGB glyph colour {:?}, sample: {:?}",
        colour.0,
        solid[0]
    );
}
