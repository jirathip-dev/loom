use super::{Dev, FrameTimes};
use crate::Screen;
use egui::{Color32, Pos2, Rect, Shape, pos2, vec2};
use loom_render::Device;

const SCREEN: Screen = Screen {
    size: (640, 360),
    scale: 2.0,
};
const TEST_FONT: &[u8] = include_bytes!("../../tests/fixtures/block.ttf");

fn flat(shape: Shape) -> Vec<Shape> {
    match shape {
        Shape::Vec(shapes) => shapes.into_iter().flat_map(flat).collect(),
        one => vec![one],
    }
}

struct Window {
    texts: Vec<String>,
    ground: Rect,
    lines: Vec<([Pos2; 2], Color32)>,
    graph: Vec<Pos2>,
}

fn window(ms: &[f32]) -> Window {
    let device = Device::recording(SCREEN.size).unwrap();
    let dev = Dev::new(&device, Some(TEST_FONT.to_vec()));
    let mut times = FrameTimes::default();
    for ms in ms {
        times.push(*ms);
    }
    let mut shapes = Vec::new();
    for second in 0_u8..3 {
        let input = egui::RawInput {
            time: Some(second.into()),
            ..egui::RawInput::default()
        };
        let mut out = dev.ctx.run_pass(input, |ctx| times.window(ctx));
        out.textures_delta.clear();
        shapes = out.shapes;
    }
    let mut made = Window {
        texts: Vec::new(),
        ground: Rect::NOTHING,
        lines: Vec::new(),
        graph: Vec::new(),
    };
    for shape in shapes.into_iter().flat_map(|clipped| flat(clipped.shape)) {
        match shape {
            Shape::Text(text) => made.texts.push(text.galley.text().to_owned()),
            Shape::Rect(rect) if rect.fill == Color32::from_black_alpha(120) => {
                made.ground = rect.rect;
            }
            Shape::LineSegment { points, stroke } => made.lines.push((points, stroke.color)),
            Shape::Path(path) => made.graph = path.points,
            _ => {}
        }
    }
    made
}

fn near(got: Pos2, want: Pos2) {
    assert!(got.distance(want) < 0.01, "{got}, not {want}");
}

#[test]
fn the_window_graphs_each_time_up_to_two_frames_of_sixty() {
    let ms = [20.0, 10.0, 1.0, 90.0];
    let made = window(&ms);
    let told = "33 fps   mean 30.25 ms   worst 90.00 ms".to_owned();
    assert!(made.texts.contains(&told), "{:?}", made.texts);
    let ground = made.ground;
    assert_eq!(ground.size(), vec2(240.0, 60.0));
    let high = |ms: f32| ground.bottom() - 60.0 * (ms * 60.0 / 2_000.0).min(1.0);
    assert_eq!(made.graph.len(), 4);
    for (x, (ms, at)) in (0_u8..).zip(ms.into_iter().zip(made.graph)) {
        near(at, pos2(ground.left() + f32::from(x), high(ms)));
    }
    let levels = [
        (1_000.0 / 60.0, Color32::YELLOW),
        (1_000.0 / 120.0, Color32::GREEN),
    ];
    for (ms, colour) in levels {
        let colour = colour.gamma_multiply(0.5);
        let line = made.lines.iter().find(|(_, own)| *own == colour);
        let ([from, to], _) = line.expect("a line of its colour");
        near(*from, pos2(ground.left(), high(ms)));
        near(*to, pos2(ground.right(), high(ms)));
    }
}

#[test]
fn times_are_empty_only_before_the_first() {
    let mut times = FrameTimes::default();
    assert!(times.is_empty());
    times.push(1.0);
    assert!(!times.is_empty());
}

#[test]
fn only_a_shown_overlay_under_the_pointer_takes_it() {
    let device = Device::recording(SCREEN.size).unwrap();
    let mut dev = Dev::new(&device, None);
    let over = |dev: &mut Dev, at: Pos2| {
        for _ in 0..3 {
            let events = vec![egui::Event::PointerMoved(at)];
            let input = egui::RawInput {
                events,
                ..egui::RawInput::default()
            };
            dev.run(input, SCREEN, |ctx| {
                let place = Rect::from_min_size(pos2(200.0, 60.0), vec2(80.0, 80.0));
                egui::Window::new("panel")
                    .fixed_rect(place)
                    .show(ctx, |ui| ui.label("sun"));
            });
        }
        dev.wants_pointer()
    };
    dev.show(true);
    assert!(dev.shown());
    assert!(!over(&mut dev, pos2(315.0, 175.0)), "beside every window");
    assert!(over(&mut dev, pos2(240.0, 100.0)), "over the panel");
    assert!(!dev.jobs.is_empty());
    dev.show(true);
    assert!(!dev.jobs.is_empty(), "still shown");
    dev.show(false);
    assert!(!dev.shown() && !dev.wants_pointer() && dev.jobs.is_empty());
}
