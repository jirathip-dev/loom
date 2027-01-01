use crate::Edges;
use winit::window::Window;
#[cfg(not(target_family = "wasm"))]
use {crate::WindowSpec, winit::window::WindowAttributes};

#[cfg(target_os = "ios")]
pub fn asked(spec: &WindowSpec) -> WindowAttributes {
    use winit::platform::ios::{ScreenEdge, WindowAttributesExtIOS};
    Window::default_attributes()
        .with_title(spec.title.clone())
        .with_prefers_status_bar_hidden(true)
        .with_prefers_home_indicator_hidden(true)
        .with_preferred_screen_edges_deferring_system_gestures(ScreenEdge::ALL)
}

#[cfg(not(any(target_os = "ios", target_family = "wasm")))]
pub fn asked(spec: &WindowSpec) -> WindowAttributes {
    let (width, height) = spec.size;
    Window::default_attributes()
        .with_title(spec.title.clone())
        .with_inner_size(winit::dpi::PhysicalSize::new(width, height))
}

pub fn canvas(window: &Window) -> (u32, u32) {
    if cfg!(target_os = "ios") {
        window.outer_size().into()
    } else {
        window.inner_size().into()
    }
}

/// How often the window's screen shows a picture, in thousandths of a hertz, where the system tells.
pub fn refreshes(window: &Window) -> Option<u32> {
    window.current_monitor()?.refresh_rate_millihertz()
}

pub fn covered(window: &Window) -> Edges {
    if !cfg!(target_os = "ios") {
        return Edges::default();
    }
    let from = window.inner_position().unwrap_or_default();
    around(canvas(window), from.into(), window.inner_size().into())
}

fn around(whole: (u32, u32), from: (i32, i32), open: (u32, u32)) -> Edges {
    let from = (from.0.max(0).unsigned_abs(), from.1.max(0).unsigned_abs());
    Edges {
        left: from.0,
        top: from.1,
        right: whole.0.saturating_sub(from.0.saturating_add(open.0)),
        bottom: whole.1.saturating_sub(from.1.saturating_add(open.1)),
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::around;
    use crate::Edges;
    #[cfg(not(target_family = "wasm"))]
    use {super::asked, crate::WindowSpec};

    #[test]
    fn what_the_open_part_leaves_is_covered() {
        let notched = around((2796, 1290), (177, 0), (2442, 1227));
        let want = Edges {
            left: 177,
            top: 0,
            right: 177,
            bottom: 63,
        };
        assert_eq!(notched, want);
        assert_eq!(around((800, 600), (0, 0), (800, 600)), Edges::default());
    }

    #[test]
    fn an_open_part_that_starts_or_ends_outside_the_window_covers_nothing_there() {
        let past = around((800, 600), (-20, 30), (900, 580));
        let want = Edges {
            top: 30,
            ..Edges::default()
        };
        assert_eq!(past, want);
        let past = around((800, 600), (30, -20), (700, 590));
        let want = Edges {
            left: 30,
            right: 70,
            bottom: 10,
            ..Edges::default()
        };
        assert_eq!(past, want);
    }

    #[cfg(not(any(target_os = "ios", target_family = "wasm")))]
    #[test]
    fn a_window_is_asked_for_by_its_title_and_its_size_in_pixels() {
        let asked = asked(&WindowSpec {
            title: "a game".into(),
            size: (1280, 720),
        });
        assert_eq!(asked.title, "a game");
        let size = winit::dpi::PhysicalSize::new(1280, 720);
        assert_eq!(asked.inner_size, Some(size.into()));
    }

    #[cfg(target_os = "ios")]
    #[test]
    fn a_window_is_asked_for_by_its_title_and_never_by_a_size() {
        let asked = asked(&WindowSpec {
            title: "a game".into(),
            size: (1280, 720),
        });
        assert_eq!(asked.title, "a game");
        assert_eq!(asked.inner_size, None);
    }
}
