use super::{Hud, text_color_mode};
use crate::{Fonts, Rgba, Screen, TextStyle, Theme, Ui, UiError, layout, pad};
use glyphon::ColorMode;
use loom_render::wgpu;
use loom_render::{Device, Extent, Eye, GpuError, Light, Mat4, Module, Scene, TargetSpec, Vec3};
use taffy::prelude::{AlignItems, Size, Style, length};

const TEST_FONT: &[u8] = include_bytes!("../../tests/fixtures/block.ttf");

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

    let small = layout(&two_layer_ui(1), &mut fonts, screen).unwrap();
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

    let bigger = layout(&two_layer_ui(6), &mut fonts, screen).unwrap();
    let err = hud
        .prepare_with(&device, &mut fonts, &bigger, |at, _, _, _, _| {
            if at == 1 {
                Err(UiError::Text("atlas full".to_owned()))
            } else {
                Ok(())
            }
        })
        .unwrap_err();
    assert_eq!(err, UiError::Text("atlas full".to_owned()));
    assert_eq!(hud.drawn, 0);
    assert!(hud.layers.iter().all(|l| l.quads.is_empty()));

    let mut frame = device.frame(&scene()).unwrap().unwrap();
    hud.record(&mut frame);
    frame.submit().unwrap();
    assert_eq!(device.recorded(), &[]);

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

fn read_texture(
    gpu: &wgpu::Device,
    queue: &wgpu::Queue,
    tex: &wgpu::Texture,
    size: (u32, u32),
) -> Vec<u8> {
    let row = size.0 * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = row.div_ceil(align) * align;
    let buffer = gpu.create_buffer(&wgpu::BufferDescriptor {
        label: Some("text readback"),
        size: u64::from(padded) * u64::from(size.1),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: None,
            },
        },
        wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.map_async(wgpu::MapMode::Read, .., move |res| {
        tx.send(res).ok();
    });
    gpu.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    rx.recv().unwrap().unwrap();
    let mapped = buffer.get_mapped_range(..).unwrap();
    let row_usize = usize::try_from(row).unwrap();
    let padded_usize = usize::try_from(padded).unwrap();
    mapped
        .chunks(padded_usize)
        .flat_map(|line| line.iter().take(row_usize).copied())
        .collect()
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
        size: wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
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
    read_texture(gpu, queue, &tex, size)
}

#[test]
fn non_srgb_target_renders_text_in_web_color_mode() {
    let size = (128, 64);
    let mut device = match Device::offscreen(size) {
        Ok(device) => device,
        Err(e) => return required(&e),
    };
    let target = device.target(TargetSpec {
        label: "non-srgb",
        format: wgpu::TextureFormat::Rgba8Unorm,
        extent: Extent::Screen,
    });
    let mut hud = Hud::for_target(&device, target);
    let mut fonts = Fonts::new([TEST_FONT.to_vec()]);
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
    let laid = layout(&ui, &mut fonts, Screen { size, scale: 1.0 }).unwrap();
    hud.prepare(&device, &mut fonts, &laid).unwrap();
    let image = render_text_to_target(&device, &hud, size, wgpu::TextureFormat::Rgba8Unorm);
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
