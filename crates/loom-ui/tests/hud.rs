use loom_render::{Device, Eye, Gpu, GpuError, Light, Mat4, Module, Scene, Vec3};
use loom_ui::taffy::prelude::{AlignItems, FlexDirection, Size, Style, length};
use loom_ui::{
    Fonts, Hud, Laid, Look, Node, Rgba, Screen, Shadow, Slice, TextStyle, Theme, Ui, UiError,
    WidgetId, fontdb, layout, pad,
};

const TEST_FONT: &[u8] = include_bytes!("fixtures/block.ttf");
const SIZE: (u32, u32) = (320, 180);
const SCREEN: Screen = Screen {
    size: SIZE,
    scale: 1.0,
};
const WHITE: Rgba = Rgba::rgb(255, 255, 255);

fn required(e: &GpuError) {
    let must = std::env::var("LOOM_GPU").is_ok_and(|gpu| gpu == "required");
    assert!(!must, "LOOM_GPU=required, but: {e}");
    eprintln!("GPU test skipped: {e}; set LOOM_GPU=required to fail instead");
}

fn scene() -> Scene {
    let (view, proj) = (Mat4::IDENTITY, Mat4::IDENTITY);
    let light = Light {
        towards: Vec3::Y,
        colour: [1.0; 3],
    };
    Scene::new(Eye { view, proj }, light, [0.0; 3], [0.0; 3])
}

fn padded(by: f32) -> Style {
    Style {
        padding: pad(by, by),
        align_items: AlignItems::START,
        gap: Size {
            width: length(20.0),
            height: length(0.0),
        },
        ..Style::default()
    }
}

fn sized(w: f32, h: f32) -> Style {
    Style {
        size: Size {
            width: length(w),
            height: length(h),
        },
        ..Style::default()
    }
}

fn flat(fill: Rgba) -> Look {
    Look {
        fill,
        border: Rgba::CLEAR,
        border_width: 0.0,
        radius: 0.0,
        shadow: Shadow::default(),
        stitch: None,
        skin: None,
    }
}

fn skinned(uv: [f32; 4], margin: f32, inset: f32) -> Look {
    Look {
        skin: Some(Slice {
            uv,
            margin: [margin, 0.0],
            inset,
        }),
        ..flat(WHITE)
    }
}

fn hotbar(fonts: &mut Fonts) -> Laid {
    let mut ui = Ui::new(Theme::cozy(), padded(20.0));
    let bar = Style {
        flex_direction: FlexDirection::Row,
        ..padded(12.0)
    };
    let card = ui.card(ui.root(), bar);
    ui.badge(card, "3");
    ui.button(card, WidgetId(1), "Plant");
    ui.button(card, WidgetId(2), "Water");
    ui.tooltip([40.0, 100.0], "Seeds left");
    layout(ui, fonts, SCREEN).unwrap()
}

fn record(device: &mut Device, module: &mut impl Module) -> usize {
    let mut frame = device.frame(&scene()).unwrap().unwrap();
    module.record(&mut frame);
    frame.submit().unwrap();
    device.recorded().len()
}

fn drawn(ui: Ui, skin: (&[u8], (u32, u32))) -> Option<Vec<u8>> {
    let mut device = Device::offscreen(SIZE).map_err(|e| required(&e)).ok()?;
    let mut fonts = Fonts::new([TEST_FONT.to_vec()]);
    let laid = layout(ui, &mut fonts, SCREEN).unwrap();
    let mut hud = Hud::new(&device);
    hud.skin(&device, skin.0, skin.1).unwrap();
    hud.prepare(&device, &mut fonts, &laid).unwrap();
    record(&mut device, &mut hud);
    assert_eq!(hud.render_error(), None);
    Some(device.pixels().unwrap())
}

fn plainly(ui: Ui) -> Option<Vec<u8>> {
    drawn(ui, (&[255; 4], (1, 1)))
}

fn pixel(image: &[u8], at: (u32, u32)) -> [u8; 4] {
    let i = usize::try_from(at.1 * SIZE.0 + at.0).unwrap();
    image.as_chunks().0[i]
}

fn near(image: &[u8], at: (u32, u32), want: [u8; 4]) {
    let got = pixel(image, at);
    let close = got.iter().zip(want).all(|(x, y)| x.abs_diff(y) <= 2);
    assert!(close, "{got:?} at {at:?}, not {want:?}");
}

#[test]
fn the_hud_records_one_pass_into_the_output_after_tone() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let mut hud = Hud::new(&gpu.device);
    let mut fonts = Fonts::new([TEST_FONT.to_vec()]);
    let laid = hotbar(&mut fonts);
    hud.prepare(&gpu.device, &mut fonts, &laid).unwrap();
    let mut frame = gpu.device.frame(&scene()).unwrap().unwrap();
    gpu.modules.tone.record(&mut frame);
    hud.record(&mut frame);
    frame.submit().unwrap();
    let passes = gpu.device.recorded().iter();
    let passes: Vec<_> = passes.map(|p| (p.pass, p.colour, p.draws)).collect();
    assert_eq!(
        passes,
        [
            ("tone", Some("toned"), 1),
            ("tone", Some("output"), 1),
            ("hud", Some("output"), 2)
        ],
        "one quad draw a layer: the card, badge and buttons, then the tooltip"
    );
}

#[test]
fn a_hud_of_nothing_to_draw_records_nothing() {
    let mut device = Device::recording(SIZE).unwrap();
    let mut hud = Hud::new(&device);
    assert_eq!(record(&mut device, &mut hud), 0, "never prepared");
    let mut none = Fonts::new([]);
    let mut db = fontdb::Database::new();
    db.load_font_data(TEST_FONT.to_vec());
    db.set_sans_serif_family("Block");
    let mut block = Fonts::from_db(db);
    assert_eq!(block.faces(), 1);
    let bare = |fonts: &mut Fonts, text: &str| {
        let mut ui = Ui::new(Theme::cozy(), Style::default());
        ui.group(ui.root(), Style::default());
        ui.text(ui.root(), text);
        layout(ui, fonts, SCREEN).unwrap()
    };
    let mut passes = |fonts: &mut Fonts, laid: &Laid| {
        hud.prepare(&device, fonts, laid).unwrap();
        record(&mut device, &mut hud)
    };
    let (empty, full, unshaped) = (
        bare(&mut none, ""),
        hotbar(&mut none),
        bare(&mut none, "hello"),
    );
    assert_eq!(passes(&mut none, &empty), 0, "no boxes or text");
    assert_eq!(passes(&mut none, &full), 1);
    assert_eq!(passes(&mut none, &empty), 0, "cleared back to empty");
    assert_eq!(passes(&mut none, &unshaped), 0, "text with no font");
    let shaped = bare(&mut block, "hello");
    assert_eq!(passes(&mut block, &shaped), 1, "text alone");
}

#[test]
fn a_skin_of_no_size_or_too_few_bytes_is_refused() {
    let device = Device::recording(SIZE).unwrap();
    let mut hud = Hud::new(&device);
    for (bytes, size) in [(0, (0, 4)), (0, (4, 0)), (12, (4, 4))] {
        let taken = hud.skin(&device, &vec![200; bytes], size);
        assert!(matches!(taken, Err(UiError::Skin(_))), "{size:?}");
    }
    assert_eq!(hud.skin(&device, &[200; 4 * 4 * 4], (4, 4)), Ok(()));
}

#[test]
fn a_card_is_its_fill_inside_its_border_and_the_screen_outside() {
    let look = Look {
        border: Rgba::rgb(200, 20, 20),
        border_width: 4.0,
        radius: 10.0,
        ..flat(Rgba::rgb(40, 160, 90))
    };
    let root = Style {
        padding: pad(100.0, 50.0),
        ..Style::default()
    };
    let mut ui = Ui::new(Theme::cozy(), root);
    ui.add(ui.root(), Node::new(sized(120.0, 80.0)).look(look));
    let Some(image) = plainly(ui) else { return };
    near(&image, (160, 90), [40, 160, 90, 255]);
    near(&image, (102, 90), [200, 20, 20, 255]);
    let clear = [(20, 20), (101, 51)].map(|at| pixel(&image, at));
    assert_eq!(clear, [[0; 4]; 2], "the screen, and a rounded corner");
}

#[test]
fn a_semi_transparent_skin_blends_premultiplied() {
    let mut ui = Ui::new(Theme::cozy(), padded(20.0));
    for from in [0.0, 0.75] {
        let look = skinned([from, 0.0, from + 0.25, 1.0], 0.0, 0.0);
        ui.add(ui.root(), Node::new(sized(80.0, 80.0)).look(look));
    }
    let (half, none) = ([255, 255, 255, 128], [255, 255, 255, 0]);
    let skin = [half, half, none, none].concat();
    let Some(image) = drawn(ui, (&skin, (4, 1))) else {
        return;
    };
    near(&image, (60, 60), [188, 188, 188, 128]);
    assert_eq!(pixel(&image, (160, 60)), [0; 4], "no white rim");
}

#[test]
fn a_box_covers_what_is_under_it_by_its_alpha() {
    let mut ui = Ui::new(Theme::cozy(), Style::default());
    let filled = |fill| Node::new(sized(200.0, 100.0)).look(flat(fill));
    let under = ui.add(ui.root(), filled(Rgba::rgb(255, 0, 0)));
    ui.add(under, filled(Rgba::rgb(0, 0, 255).alpha(128)));
    if let Some(image) = plainly(ui) {
        near(&image, (100, 50), [187, 0, 188, 255]);
    }
}

#[test]
fn an_error_says_what_failed() {
    let why = || "too wide".to_owned();
    let told = [
        (UiError::Layout(why()), "the layout failed: too wide"),
        (
            UiError::Text(why()),
            "the text could not be prepared: too wide",
        ),
        (UiError::Skin(why()), "the skin image is invalid: too wide"),
    ];
    for (error, text) in told {
        assert_eq!(error.to_string(), text);
    }
}

#[test]
fn a_skin_edge_does_not_bleed_clear_texel_colour() {
    let mut ui = Ui::new(Theme::cozy(), padded(20.0));
    let whole = skinned([0.0, 0.0, 1.0, 1.0], 0.0, 0.0);
    ui.add(ui.root(), Node::new(sized(200.0, 80.0)).look(whole));
    let skin = [0, 0, 0, 255, 255, 255, 255, 0];
    let Some(image) = drawn(ui, (&skin, (2, 1))) else {
        return;
    };
    assert_eq!(pixel(&image, (40, 60)), [0, 0, 0, 255], "opaque black");
    near(&image, (120, 60), [0, 0, 0, 128]);
    assert_eq!(pixel(&image, (200, 60)), [0; 4], "clear white");
}

#[test]
fn a_skinned_atlas_region_does_not_bleed_into_its_neighbour() {
    let look = Look {
        radius: 12.0,
        ..skinned([0.0, 0.0, 0.5, 1.0], 0.1, 10.0)
    };
    let mut ui = Ui::new(Theme::cozy(), padded(20.3));
    ui.add(ui.root(), Node::new(sized(80.0, 80.0)).look(look));
    let (green, red) = ([0, 200, 0, 255], [255, 0, 0, 255]);
    let skin = [green, green, red, red].concat();
    let Some(image) = drawn(ui, (&skin, (4, 1))) else {
        return;
    };
    near(&image, (60, 60), green);
    let bled = image.as_chunks::<4>().0.iter().any(|px| px[0] != 0);
    assert!(
        !bled,
        "red of the neighbouring region on the box or its fringe"
    );
}

#[test]
fn text_draws_glyphs_in_the_requested_srgb_colour() {
    let style = TextStyle {
        size: 40.0,
        line: 40.0,
        colour: Rgba::rgb(128, 200, 60),
    };
    let mut ui = Ui::new(Theme::cozy(), padded(40.0));
    ui.styled_text(ui.root(), "MM", style);
    let Some(image) = plainly(ui) else { return };
    let solid = (0..SIZE.1).flat_map(|y| (0..SIZE.0).map(move |x| (x, y)));
    let solid: Vec<_> = solid.filter(|at| pixel(&image, *at)[3] == 255).collect();
    assert_ne!(solid.len(), 0, "no solid glyph pixels");
    for at in solid {
        near(&image, at, style.colour.0);
    }
    assert_eq!(pixel(&image, (10, 10)), [0; 4], "outside the text");
}

#[cfg(feature = "dev")]
mod dev {
    use super::{SCREEN, SIZE, near, pixel, record, required};
    use loom_render::{Attach, Device, Frame, Module, Target};
    use loom_ui::{Dev, FrameTimes, egui};

    struct OverClear<'a>(&'a mut Dev, Target);

    impl Module for OverClear<'_> {
        fn record(&mut self, frame: &mut Frame<'_>) {
            let _ = frame.pass("clear", Some(Attach::clear(self.1)), None);
            self.0.record(frame);
        }
    }

    fn drawn(device: &mut Device, dev: &mut Dev) -> Vec<u8> {
        let output = device.output();
        record(device, &mut OverClear(dev, output));
        device.pixels().unwrap()
    }

    fn swatch(dev: &mut Dev) {
        let at = egui::Rect::from_min_size(egui::pos2(200.0, 20.0), egui::vec2(60.0, 60.0));
        dev.run(egui::RawInput::default(), SCREEN, |ctx| {
            ctx.debug_painter().rect_filled(at, 0.0, egui::Color32::RED);
        });
    }

    #[test]
    fn hidden_the_overlay_runs_and_records_nothing() {
        let mut device = Device::recording(SIZE).unwrap();
        let mut dev = Dev::new(&device, None);
        dev.run(egui::RawInput::default(), SCREEN, |_| {
            panic!("a hidden overlay ran a panel")
        });
        assert_eq!(dev.ctx.cumulative_pass_nr(), 0);
        record(&mut device, &mut dev);
        assert!(!dev.shown() && !dev.wants_pointer());
    }

    #[test]
    fn the_overlay_draws_while_it_is_shown_even_after_a_skipped_frame() {
        let mut device = match Device::offscreen(SIZE) {
            Ok(device) => device,
            Err(e) => return required(&e),
        };
        let mut dev = Dev::new(&device, None);
        assert!(drawn(&mut device, &mut dev).iter().all(|byte| *byte == 0));
        dev.toggle();
        dev.times.push(16.0);
        swatch(&mut dev);
        for passes in [2, 3] {
            swatch(&mut dev);
            assert_eq!(dev.ctx.cumulative_pass_nr(), passes);
            let image = drawn(&mut device, &mut dev);
            near(&image, (230, 50), [255, 0, 0, 255]);
            assert_eq!(pixel(&image, (310, 170)), [0; 4], "outside the overlay");
        }
        dev.toggle();
        assert!(drawn(&mut device, &mut dev).iter().all(|byte| *byte == 0));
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
