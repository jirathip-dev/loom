use loom_render::{Device, Eye, Gpu, GpuError, Light, Mat4, Module, Scene, Vec3};
use loom_ui::taffy::prelude::{AlignItems, FlexDirection, Size, Style, length};
use loom_ui::{
    Fonts, Hud, Laid, Look, Rgba, Screen, Shadow, Slice, TextStyle, Theme, Ui, UiError, WidgetId,
    fontdb, layout, pad,
};

const TEST_FONT: &[u8] = include_bytes!("fixtures/block.ttf");
const SIZE: (u32, u32) = (320, 180);
const SCREEN: Screen = Screen {
    size: SIZE,
    scale: 1.0,
};

fn test_fonts() -> Fonts {
    Fonts::new([TEST_FONT.to_vec()])
}

fn required(e: &GpuError) {
    assert_ne!(
        std::env::var("LOOM_GPU").as_deref(),
        Ok("required"),
        "LOOM_GPU=required, but: {e}"
    );
    eprintln!("GPU test skipped: {e}; set LOOM_GPU=required to fail instead");
}

fn scene() -> Scene {
    let eye = Eye {
        view: Mat4::IDENTITY,
        proj: Mat4::IDENTITY,
    };
    let light = Light {
        towards: Vec3::Y,
        colour: [1.0; 3],
    };
    Scene::new(eye, light, [0.0; 3], [0.0; 3])
}

fn hotbar(fonts: &mut Fonts) -> Laid {
    let root = Style {
        padding: pad(20.0, 20.0),
        align_items: AlignItems::START,
        ..Style::default()
    };
    let mut ui = Ui::new(Theme::cozy(), root);
    let bar = Style {
        flex_direction: FlexDirection::Row,
        padding: pad(12.0, 12.0),
        gap: Size {
            width: length(8.0),
            height: length(0.0),
        },
        ..Style::default()
    };
    let card = ui.card(ui.root(), bar);
    ui.badge(card, "3");
    ui.button(card, WidgetId(1), "Plant");
    ui.button(card, WidgetId(2), "Water");
    ui.tooltip([40.0, 100.0], "Seeds left");
    layout(ui, fonts, SCREEN).unwrap()
}

#[test]
fn the_hud_records_one_pass_into_the_output_after_tone() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let mut hud = Hud::new(&gpu.device);
    let mut fonts = test_fonts();
    let laid = hotbar(&mut fonts);
    hud.prepare(&gpu.device, &mut fonts, &laid).unwrap();
    let mut frame = gpu.device.frame(&scene()).unwrap().unwrap();
    gpu.modules.tone.record(&mut frame);
    hud.record(&mut frame);
    frame.submit().unwrap();
    let passes: Vec<_> = gpu
        .device
        .recorded()
        .iter()
        .map(|p| (p.pass, p.colour, p.draws))
        .collect();
    assert_eq!(
        passes,
        vec![("tone", Some("output"), 1), ("hud", Some("output"), 2)],
        "one quad draw a layer: the card, badge and buttons, then the tooltip"
    );
}

#[test]
fn an_empty_hud_records_nothing() {
    let mut device = Device::recording(SIZE).unwrap();
    let mut hud = Hud::new(&device);
    let mut frame = device.frame(&scene()).unwrap().unwrap();
    hud.record(&mut frame);
    frame.submit().unwrap();
    assert_eq!(device.recorded(), &[], "never prepared");

    let mut fonts = Fonts::new([]);
    let mut empty = Ui::new(Theme::cozy(), Style::default());
    let root = empty.root();
    empty.group(root, Style::default());
    let empty_laid = layout(empty, &mut fonts, SCREEN).unwrap();
    hud.prepare(&device, &mut fonts, &empty_laid).unwrap();
    let mut frame = device.frame(&scene()).unwrap().unwrap();
    hud.record(&mut frame);
    frame.submit().unwrap();
    assert_eq!(device.recorded(), &[], "prepared with no boxes or text");

    let full = hotbar(&mut fonts);
    hud.prepare(&device, &mut fonts, &full).unwrap();
    let mut frame = device.frame(&scene()).unwrap().unwrap();
    hud.record(&mut frame);
    frame.submit().unwrap();
    assert_eq!(device.recorded().len(), 1);

    hud.prepare(&device, &mut fonts, &empty_laid).unwrap();
    let mut frame = device.frame(&scene()).unwrap().unwrap();
    hud.record(&mut frame);
    frame.submit().unwrap();
    assert_eq!(device.recorded(), &[], "cleared back to empty");

    let text_only = || {
        let mut ui = Ui::new(Theme::cozy(), Style::default());
        ui.text(ui.root(), "hello");
        ui
    };
    let no_glyphs = layout(text_only(), &mut fonts, SCREEN).unwrap();
    hud.prepare(&device, &mut fonts, &no_glyphs).unwrap();
    let mut frame = device.frame(&scene()).unwrap().unwrap();
    hud.record(&mut frame);
    frame.submit().unwrap();
    assert_eq!(device.recorded(), &[], "text with no font draws nothing");

    let mut db = fontdb::Database::new();
    db.load_font_data(TEST_FONT.to_vec());
    db.set_sans_serif_family("Block");
    let mut loaded = Fonts::from_db(db);
    assert_eq!(loaded.faces(), 1);
    let with_glyphs = layout(text_only(), &mut loaded, SCREEN).unwrap();
    hud.prepare(&device, &mut loaded, &with_glyphs).unwrap();
    let mut frame = device.frame(&scene()).unwrap().unwrap();
    hud.record(&mut frame);
    frame.submit().unwrap();
    assert_eq!(
        device.recorded().len(),
        1,
        "text-only HUD with a font still records a pass"
    );
}

#[test]
fn a_skin_is_taken_and_drawn_with() {
    let mut device = Device::recording(SIZE).unwrap();
    let mut hud = Hud::new(&device);
    assert!(matches!(
        hud.skin(&device, &[], (0, 4)),
        Err(UiError::Skin(_))
    ));
    assert!(matches!(
        hud.skin(&device, &[], (4, 0)),
        Err(UiError::Skin(_))
    ));
    assert!(matches!(
        hud.skin(&device, &[200; 12], (4, 4)),
        Err(UiError::Skin(_))
    ));
    hud.skin(&device, &[200; 4 * 4 * 4], (4, 4)).unwrap();
    let mut fonts = Fonts::new([]);
    let laid = hotbar(&mut fonts);
    hud.prepare(&device, &mut fonts, &laid).unwrap();
    let mut frame = device.frame(&scene()).unwrap().unwrap();
    hud.record(&mut frame);
    frame.submit().unwrap();
    assert_eq!(device.recorded().len(), 1);
}

fn pixel(image: &[u8], at: (u32, u32)) -> [u8; 4] {
    let i = usize::try_from((at.1 * SIZE.0 + at.0) * 4).unwrap();
    [image[i], image[i + 1], image[i + 2], image[i + 3]]
}

#[test]
fn a_card_is_its_fill_inside_its_border_and_the_screen_outside() {
    let mut device = match Device::offscreen(SIZE) {
        Ok(device) => device,
        Err(e) => return required(&e),
    };
    let fill = Rgba::rgb(40, 160, 90);
    let look = Look {
        fill,
        border: Rgba::rgb(200, 20, 20),
        border_width: 4.0,
        radius: 10.0,
        shadow: Shadow::default(),
        stitch: None,
        skin: None,
    };
    let mut ui = Ui::new(
        Theme::cozy(),
        Style {
            padding: pad(100.0, 50.0),
            ..Style::default()
        },
    );
    let root = ui.root();
    ui.add(
        root,
        loom_ui::Node::new(Style {
            size: Size {
                width: length(120.0),
                height: length(80.0),
            },
            ..Style::default()
        })
        .look(look),
    );
    let mut fonts = Fonts::new([]);
    let laid = layout(ui, &mut fonts, SCREEN).unwrap();
    let mut hud = Hud::new(&device);
    hud.prepare(&device, &mut fonts, &laid).unwrap();
    let mut frame = device.frame(&scene()).unwrap().unwrap();
    hud.record(&mut frame);
    frame.submit().unwrap();
    let image = device.pixels().unwrap();
    let near = |a: [u8; 4], b: [u8; 4]| a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 2);
    assert!(
        near(pixel(&image, (160, 90)), fill.0),
        "the centre: {:?}",
        pixel(&image, (160, 90))
    );
    assert!(
        near(pixel(&image, (102, 90)), [200, 20, 20, 255]),
        "the border: {:?}",
        pixel(&image, (102, 90))
    );
    assert_eq!(
        pixel(&image, (20, 20)),
        [0; 4],
        "the screen, cleared and not drawn over"
    );
    assert_eq!(pixel(&image, (101, 51)), [0; 4], "a rounded corner");
}

fn skin_look(uv: [f32; 4]) -> Look {
    Look {
        fill: Rgba::rgb(255, 255, 255),
        border: Rgba::CLEAR,
        border_width: 0.0,
        radius: 0.0,
        shadow: Shadow::default(),
        stitch: None,
        skin: Some(Slice {
            uv,
            margin: [0.0, 0.0],
            inset: 0.0,
        }),
    }
}

fn skinned_ui() -> Ui {
    let mut ui = Ui::new(
        Theme::cozy(),
        Style {
            flex_direction: FlexDirection::Row,
            padding: pad(20.0, 20.0),
            gap: Size {
                width: length(20.0),
                height: length(0.0),
            },
            ..Style::default()
        },
    );
    let root = ui.root();
    let box_style = Style {
        size: Size {
            width: length(80.0),
            height: length(80.0),
        },
        ..Style::default()
    };
    ui.add(
        root,
        loom_ui::Node::new(box_style.clone()).look(skin_look([0.0, 0.0, 0.25, 1.0])),
    );
    ui.add(
        root,
        loom_ui::Node::new(box_style).look(skin_look([0.75, 0.0, 1.0, 1.0])),
    );
    ui
}

fn render_skinned(device: &mut Device, ui: Ui, skin: &[u8], size: (u32, u32)) -> Vec<u8> {
    let mut fonts = Fonts::new([]);
    let laid = layout(ui, &mut fonts, SCREEN).unwrap();
    let mut hud = Hud::new(device);
    hud.skin(device, skin, size).unwrap();
    hud.prepare(device, &mut fonts, &laid).unwrap();
    let mut frame = device.frame(&scene()).unwrap().unwrap();
    hud.record(&mut frame);
    frame.submit().unwrap();
    device.pixels().unwrap()
}

fn near(a: [u8; 4], b: [u8; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 2)
}

#[test]
fn a_semi_transparent_skin_blends_premultiplied() {
    let mut device = match Device::offscreen(SIZE) {
        Ok(device) => device,
        Err(e) => return required(&e),
    };
    let skin = [
        255, 255, 255, 128, 255, 255, 255, 128, 255, 255, 255, 0, 255, 255, 255, 0,
    ];
    let image = render_skinned(&mut device, skinned_ui(), &skin, (4, 1));
    assert!(
        near(pixel(&image, (60, 60)), [188, 188, 188, 128]),
        "50% alpha straight-white skin premultiplies in linear light: {:?}",
        pixel(&image, (60, 60))
    );
    assert_eq!(
        pixel(&image, (160, 60)),
        [0, 0, 0, 0],
        "0% alpha straight-white skin leaves no white rim"
    );
}

#[test]
fn a_skin_edge_does_not_bleed_clear_texel_colour() {
    let mut device = match Device::offscreen(SIZE) {
        Ok(device) => device,
        Err(e) => return required(&e),
    };
    let skin = [0, 0, 0, 255, 255, 255, 255, 0];
    let mut ui = Ui::new(
        Theme::cozy(),
        Style {
            padding: pad(20.0, 20.0),
            ..Style::default()
        },
    );
    let root = ui.root();
    ui.add(
        root,
        loom_ui::Node::new(Style {
            size: Size {
                width: length(200.0),
                height: length(80.0),
            },
            ..Style::default()
        })
        .look(skin_look([0.0, 0.0, 1.0, 1.0])),
    );
    let image = render_skinned(&mut device, ui, &skin, (2, 1));
    assert_eq!(
        pixel(&image, (40, 60)),
        [0, 0, 0, 255],
        "opaque black texel"
    );
    assert!(
        near(pixel(&image, (120, 60)), [0, 0, 0, 128]),
        "filtered edge across opaque black and clear white carries no hidden white: {:?}",
        pixel(&image, (120, 60))
    );
    assert_eq!(pixel(&image, (200, 60)), [0, 0, 0, 0], "clear white texel");
}

#[test]
fn a_skinned_atlas_region_does_not_bleed_into_its_neighbour() {
    let mut device = match Device::offscreen(SIZE) {
        Ok(device) => device,
        Err(e) => return required(&e),
    };
    let skin = [
        0, 200, 0, 255, 0, 200, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255,
    ];
    let look = Look {
        fill: Rgba::rgb(255, 255, 255),
        border: Rgba::CLEAR,
        border_width: 0.0,
        radius: 12.0,
        shadow: Shadow::default(),
        stitch: None,
        skin: Some(Slice {
            uv: [0.0, 0.0, 0.5, 1.0],
            margin: [0.1, 0.0],
            inset: 10.0,
        }),
    };
    let mut ui = Ui::new(
        Theme::cozy(),
        Style {
            padding: pad(20.3, 20.3),
            ..Style::default()
        },
    );
    let root = ui.root();
    ui.add(
        root,
        loom_ui::Node::new(Style {
            size: Size {
                width: length(80.0),
                height: length(80.0),
            },
            ..Style::default()
        })
        .look(look),
    );
    let image = render_skinned(&mut device, ui, &skin, (4, 1));
    assert!(
        near(pixel(&image, (60, 60)), [0, 200, 0, 255]),
        "centre is green: {:?}",
        pixel(&image, (60, 60))
    );
    assert!(
        image.as_chunks::<4>().0.iter().all(|px| px[0] == 0),
        "no pixel on the box or its antialiased fringe bleeds red from the neighbouring atlas region"
    );
}

#[test]
fn text_draws_glyphs_in_the_requested_srgb_colour() {
    let mut device = match Device::offscreen(SIZE) {
        Ok(device) => device,
        Err(e) => return required(&e),
    };
    let colour = Rgba::rgb(128, 200, 60);
    let mut ui = Ui::new(
        Theme::cozy(),
        Style {
            padding: pad(40.0, 40.0),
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
    let mut fonts = test_fonts();
    let laid = layout(ui, &mut fonts, SCREEN).unwrap();
    let mut hud = Hud::new(&device);
    hud.prepare(&device, &mut fonts, &laid).unwrap();
    let mut frame = device.frame(&scene()).unwrap().unwrap();
    hud.record(&mut frame);
    frame.submit().unwrap();
    assert!(hud.render_error().is_none());
    let image = device.pixels().unwrap();
    let solid: Vec<[u8; 4]> = image
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] == 255)
        .copied()
        .collect();
    assert!(!solid.is_empty(), "expected solid glyph pixels");
    assert!(
        solid.iter().all(|px| near(*px, colour.0)),
        "sRGB output renders glyph in {:?}, sample: {:?}",
        colour.0,
        solid[0]
    );
    assert_eq!(
        pixel(&image, (10, 10)),
        [0, 0, 0, 0],
        "outside the text stays cleared"
    );
}

#[cfg(feature = "dev")]
mod dev {
    use super::{SCREEN, SIZE, pixel, required, scene};
    use loom_render::{Attach, Device, Gpu, Module};
    use loom_ui::{Dev, FrameTimes, egui};

    #[test]
    fn hidden_the_overlay_runs_and_records_nothing() {
        let mut gpu = Gpu::recording(SIZE).unwrap();
        let mut dev = Dev::new(&gpu.device, None);
        assert!(!dev.shown());
        dev.run(egui::RawInput::default(), SCREEN, |_| {
            panic!("a hidden overlay ran a panel")
        });
        assert_eq!(dev.ctx.cumulative_pass_nr(), 0);
        let mut frame = gpu.device.frame(&scene()).unwrap().unwrap();
        dev.record(&mut frame);
        frame.submit().unwrap();
        assert!(!dev.wants_pointer());
    }

    #[test]
    fn shown_the_overlay_runs_its_panels_and_records_over_the_frame() {
        let mut gpu = Gpu::recording(SIZE).unwrap();
        let mut dev = Dev::new(&gpu.device, None);
        dev.toggle();
        dev.times.push(16.0);
        let mut ran = 0;
        for _ in 0..2 {
            dev.run(egui::RawInput::default(), SCREEN, |ctx| {
                egui::Window::new("light").show(ctx, |ui| ui.label("sun"));
                ran += 1;
            });
            let mut frame = gpu.device.frame(&scene()).unwrap().unwrap();
            gpu.modules.tone.record(&mut frame);
            dev.record(&mut frame);
            frame.submit().unwrap();
        }
        assert_eq!((ran, dev.ctx.cumulative_pass_nr()), (2, 2));
        dev.toggle();
        assert!(!dev.shown());
    }

    fn render_dev(device: &mut Device, dev: &mut Dev) -> Vec<u8> {
        let output = device.output();
        let mut frame = device.frame(&scene()).unwrap().unwrap();
        let _ = frame.pass("clear", Some(Attach::clear(output)), None);
        dev.record(&mut frame);
        frame.submit().unwrap();
        device.pixels().unwrap()
    }

    #[test]
    fn shown_the_overlay_draws_into_the_output_and_hiding_stops_it() {
        let mut device = match Device::offscreen(SIZE) {
            Ok(device) => device,
            Err(e) => return required(&e),
        };
        let mut dev = Dev::new(&device, None);
        let hidden = render_dev(&mut device, &mut dev);
        assert!(
            hidden.iter().all(|&b| b == 0),
            "hidden overlay leaves output untouched"
        );

        dev.toggle();
        dev.times.push(16.0);
        let swatch = egui::Color32::from_rgb(200, 40, 120);
        let mut ran = 0;
        for _ in 0..2 {
            dev.run(egui::RawInput::default(), SCREEN, |ctx| {
                egui::Window::new("light").show(ctx, |ui| ui.label("sun"));
                ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::unique("swatch"),
                ))
                .rect_filled(
                    egui::Rect::from_min_size(egui::pos2(200.0, 20.0), egui::vec2(60.0, 60.0)),
                    0.0,
                    swatch,
                );
                ran += 1;
            });
            let image = render_dev(&mut device, &mut dev);
            let near = |a: [u8; 4], b: [u8; 4]| a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 2);
            assert!(
                near(pixel(&image, (230, 50)), [200, 40, 120, 255]),
                "panel swatch drawn into the output: {:?}",
                pixel(&image, (230, 50))
            );
            assert_eq!(
                pixel(&image, (310, 170)),
                [0, 0, 0, 0],
                "outside overlay remains cleared"
            );
        }
        assert_eq!((ran, dev.ctx.cumulative_pass_nr()), (2, 2));

        dev.toggle();
        let after_hide = render_dev(&mut device, &mut dev);
        assert!(
            after_hide.iter().all(|&b| b == 0),
            "hiding the overlay stops Dev::record from drawing"
        );
    }

    #[test]
    fn an_overlay_run_on_a_skipped_frame_still_uploads_its_textures() {
        let mut device = match Device::offscreen(SIZE) {
            Ok(device) => device,
            Err(e) => return required(&e),
        };
        let mut dev = Dev::new(&device, None);
        dev.toggle();
        let red = egui::Color32::RED;
        let at = egui::Rect::from_min_size(egui::pos2(200.0, 20.0), egui::vec2(60.0, 60.0));
        for _ in 0..2 {
            dev.run(egui::RawInput::default(), SCREEN, |ctx| {
                ctx.debug_painter().rect_filled(at, 0.0, red);
            });
        }
        let image = render_dev(&mut device, &mut dev);
        assert_eq!(pixel(&image, (230, 50)), [255, 0, 0, 255]);
    }

    #[test]
    fn frame_times_keep_the_last_frames_and_drop_nonsense() {
        let mut times = FrameTimes::default();
        assert_eq!((times.fps(), times.worst()), (0.0, 0.0));
        for ms in [f32::NAN, -1.0, 0.0, f32::INFINITY] {
            times.push(ms);
        }
        assert!(times.is_empty());
        for _ in 0..FrameTimes::KEPT {
            times.push(20.0);
        }
        times.push(10.0);
        assert_eq!(times.len(), FrameTimes::KEPT);
        assert!((times.mean() - (20.0 * 239.0 + 10.0) / 240.0).abs() < 1e-4);
        assert!((times.fps() - 1000.0 / times.mean()).abs() < 1e-3);
        assert_eq!(times.worst(), 20.0);
    }
}
