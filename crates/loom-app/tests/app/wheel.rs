use winit::event::DeviceId;

mod game {
    use loom_app::{MouseScrollDelta, TouchPhase, WindowEvent};

    #[derive(Debug, PartialEq)]
    pub enum Zoom {
        Notches(f32),
        Glide(f64),
        Settle,
    }

    pub fn zoom(event: &WindowEvent) -> Option<Zoom> {
        let WindowEvent::MouseWheel { delta, phase, .. } = event else {
            return None;
        };
        Some(match (delta, phase) {
            (_, TouchPhase::Ended | TouchPhase::Cancelled) => Zoom::Settle,
            (MouseScrollDelta::LineDelta(_, lines), _) => Zoom::Notches(*lines),
            (MouseScrollDelta::PixelDelta(by), _) => Zoom::Glide(by.y),
        })
    }

    pub fn notches(lines: f32) -> MouseScrollDelta {
        MouseScrollDelta::LineDelta(0.0, lines)
    }

    pub fn glide(pixels: f64) -> MouseScrollDelta {
        MouseScrollDelta::PixelDelta((0.0, pixels).into())
    }
}

use game::Zoom::{Glide, Notches, Settle};
use game::{glide, notches, zoom};
use loom_app::{TouchPhase, WindowEvent};

#[test]
fn a_game_tells_a_mouse_wheel_from_a_trackpad_by_the_names_loom_app_exports() {
    for (delta, phase, want) in [
        (notches(1.0), TouchPhase::Moved, Notches(1.0)),
        (notches(-3.0), TouchPhase::Moved, Notches(-3.0)),
        (glide(0.5), TouchPhase::Started, Glide(0.5)),
        (glide(-20.0), TouchPhase::Moved, Glide(-20.0)),
        (glide(0.0), TouchPhase::Ended, Settle),
        (glide(0.0), TouchPhase::Cancelled, Settle),
    ] {
        let event = WindowEvent::MouseWheel {
            device_id: DeviceId::dummy(),
            delta,
            phase,
        };
        assert_eq!(zoom(&event), Some(want), "{event:?}");
    }
    assert_eq!(zoom(&WindowEvent::Focused(true)), None);
}
