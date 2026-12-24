use crate::look::srgb_byte;
use crate::{Laid, Look, NodeId, Placed, Pointer, Rect, Rgba, Screen, WidgetId};

const LINEAR_KNEE_BYTE: u8 = 10;
const SRGB_KNEE: f32 = 0.003_130_8;

#[kani::proof]
fn rgba_linear_alpha_exact_and_channels_finite_non_negative() {
    let colour = Rgba(kani::any());
    let [r, g, b, a] = colour.linear();
    assert_eq!(a, f32::from(colour.0[3]) / 255.0);
    assert!((0.0..=1.0).contains(&a));
    for c in [r, g, b] {
        assert!(c.is_finite());
        assert!(c >= 0.0);
    }
}

#[kani::proof]
fn rgba_linear_is_premultiplied_on_exact_branches() {
    let byte: u8 = kani::any();
    let alpha: u8 = kani::any();
    kani::assume(byte <= LINEAR_KNEE_BYTE || byte == u8::MAX);
    let [c, _, _, a] = Rgba([byte, 0, 0, alpha]).linear();
    assert!(c >= 0.0);
    assert!(c <= a);
    if byte == 0 || alpha == 0 {
        assert_eq!(c, 0.0);
    }
    if byte == u8::MAX {
        assert_eq!(c, a);
    }
}

#[kani::proof]
fn rgba_linear_transparent_is_all_zero() {
    let colour = Rgba([kani::any(), kani::any(), kani::any(), 0]);
    let [r, g, b, a] = colour.linear();
    assert_eq!(a, 0.0);
    assert_eq!([r, g, b], [0.0; 3]);
}

#[kani::proof]
fn srgb_byte_endpoints_and_out_of_range_saturate() {
    let x: f32 = kani::any();
    kani::assume(!x.is_nan());
    let byte = srgb_byte(x);
    if x <= 0.0 {
        assert_eq!(byte, 0);
    }
    if x >= 1.0 {
        assert_eq!(byte, u8::MAX);
    }
    assert_eq!(srgb_byte(0.0), 0);
    assert_eq!(srgb_byte(1.0), u8::MAX);
}

#[kani::proof]
fn srgb_byte_monotonic_on_linear_segment() {
    let x: f32 = kani::any();
    let y: f32 = kani::any();
    kani::assume(x <= y);
    kani::assume(y <= SRGB_KNEE);
    assert!(srgb_byte(x) <= srgb_byte(y));
    assert!(srgb_byte(y) <= LINEAR_KNEE_BYTE);
}

#[kani::proof]
fn screen_scale_is_positive_finite_and_logical_never_nan() {
    let screen = Screen {
        size: (kani::any(), kani::any()),
        scale: kani::any(),
    };
    let scale = screen.scale();
    assert!(scale.is_finite());
    assert!(scale > 0.0);
    if screen.scale.is_finite() && screen.scale > 0.0 {
        assert_eq!(scale, screen.scale);
    } else {
        assert_eq!(scale, 1.0);
    }
    for side in screen.logical() {
        assert!(!side.is_nan());
        assert!(side >= 0.0);
    }
}

#[kani::proof]
fn screen_logical_finite_when_scale_invalid_or_at_least_one() {
    let screen = Screen {
        size: (kani::any(), kani::any()),
        scale: kani::any(),
    };
    kani::assume(!(screen.scale.is_finite() && screen.scale > 0.0) || screen.scale >= 1.0);
    for side in screen.logical() {
        assert!(side.is_finite());
        assert!((0.0..=f32::from(u16::MAX)).contains(&side));
    }
}

#[kani::proof]
fn rect_contains_never_panics_and_needs_positive_sides() {
    let rect = Rect {
        x: kani::any(),
        y: kani::any(),
        w: kani::any(),
        h: kani::any(),
    };
    if rect.contains(kani::any(), kani::any()) {
        assert!(rect.w > 0.0);
        assert!(rect.h > 0.0);
    }
}

fn any_hit() -> Option<Placed> {
    let present: bool = kani::any();
    let drawn: bool = kani::any();
    let widget: bool = kani::any();
    present.then(|| Placed {
        node: NodeId {
            ui: 0,
            at: taffy::NodeId::new(0),
        },
        rect: Rect::default(),
        look: drawn.then(Look::default),
        id: widget.then(|| WidgetId(kani::any::<u8>().into())),
        layer: 0,
    })
}

fn any_pointer() -> Pointer {
    let mut pointer = Pointer::new();
    let _ = pointer.step(any_hit().as_ref(), kani::any());
    let _ = pointer.step(any_hit().as_ref(), kani::any());
    pointer
}

#[kani::proof]
fn pointer_hot_and_over_hud_follow_the_hit() {
    let mut pointer = any_pointer();
    let hit = any_hit();
    let _ = pointer.step(hit.as_ref(), kani::any());
    assert_eq!(pointer.over_hud(), hit.is_some());
    assert_eq!(pointer.hot(), hit.and_then(|placed| placed.id));
    if pointer.hot().is_some() {
        assert!(pointer.over_hud());
    }
}

#[kani::proof]
fn pointer_clicks_only_on_release_over_the_held_widget() {
    let mut pointer = Pointer::new();
    let first_down: bool = kani::any();
    let _ = pointer.step(any_hit().as_ref(), first_down);
    let held_before = pointer.held();
    let down: bool = kani::any();
    let clicked = pointer.step(any_hit().as_ref(), down);
    match (first_down, down) {
        (false, true) => {
            assert_eq!(clicked, None);
            assert_eq!(pointer.held(), pointer.hot());
        }
        (true, false) => {
            assert_eq!(pointer.held(), None);
            if let Some(id) = clicked {
                assert_eq!(Some(id), held_before);
                assert_eq!(Some(id), pointer.hot());
            } else {
                assert!(held_before.is_none() || held_before != pointer.hot());
            }
        }
        _ => {
            assert_eq!(clicked, None);
            assert_eq!(pointer.held(), held_before);
        }
    }
}

#[kani::proof]
fn pointer_clicks_at_most_once_per_press() {
    let mut pointer = Pointer::new();
    assert_eq!(pointer.step(any_hit().as_ref(), false), None);
    assert_eq!(pointer.held(), None);
    let pressed: bool = kani::any();
    let _ = pointer.step(any_hit().as_ref(), pressed);
    let _ = pointer.step(any_hit().as_ref(), false);
    assert_eq!(pointer.held(), None);
    assert_eq!(pointer.step(any_hit().as_ref(), false), None);
}

#[kani::proof]
fn pointer_update_without_a_position_misses_the_hud() {
    let laid = Laid {
        screen: Screen {
            size: (kani::any(), kani::any()),
            scale: kani::any(),
        },
        boxes: Vec::new(),
        texts: Vec::new(),
    };
    let mut pointer = any_pointer();
    let held_before = pointer.held();
    let down: bool = kani::any();
    let clicked = pointer.update(&laid, None, down);
    assert!(!pointer.over_hud());
    assert_eq!(pointer.hot(), None);
    assert_eq!(clicked, None);
    if down {
        assert!(pointer.held().is_none() || pointer.held() == held_before);
    }
}

#[kani::proof]
#[kani::unwind(7)]
fn a_drawn_box_blocks_the_widget_under_it() {
    let rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 8.0,
        h: 8.0,
    };
    let any_box = || Placed {
        rect,
        ..any_hit().unwrap_or(Placed {
            node: NodeId {
                ui: 0,
                at: taffy::NodeId::new(0),
            },
            rect,
            look: None,
            id: None,
            layer: 0,
        })
    };
    let (under, over) = (any_box(), any_box());
    let shown = |placed: &Placed| placed.look.is_some() || placed.id.is_some();
    let top = [over, under].into_iter().find(shown);
    let laid = Laid {
        screen: Screen {
            size: (8, 8),
            scale: 1.0,
        },
        boxes: vec![under, over],
        texts: Vec::new(),
    };
    let hit = laid.topmost([4.0, 4.0]);
    assert_eq!(hit.is_some(), top.is_some());
    assert_eq!(
        hit.and_then(|placed| placed.id),
        top.and_then(|placed| placed.id)
    );
}
