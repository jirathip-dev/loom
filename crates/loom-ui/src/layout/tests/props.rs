use super::*;
use crate::{NodeId, TextStyle};
use proptest::collection::vec;
use proptest::prelude::*;

#[derive(Clone, Copy, Debug)]
struct Asked {
    under: prop::sample::Index,
    size: [f32; 2],
    over: Option<[f32; 2]>,
    is_drawn: bool,
    is_widget: bool,
    says: bool,
}

fn asked() -> impl Strategy<Value = Asked> {
    let size = [1.0..300.0_f32, 1.0..200.0_f32];
    let over = proptest::option::weighted(0.3, [0.0..700.0_f32, 0.0..500.0_f32]);
    let kinds = (any::<bool>(), any::<bool>(), any::<bool>());
    (any::<prop::sample::Index>(), size, over, kinds).prop_map(
        |(under, size, over, (is_drawn, is_widget, says))| Asked {
            under,
            size,
            over,
            is_drawn,
            is_widget,
            says,
        },
    )
}

fn made(all: &[Asked]) -> (Ui, Vec<(NodeId, NodeId)>) {
    let mut ui = Ui::new(Theme::cozy(), row());
    let mut nodes = vec![(ui.root(), ui.root())];
    for (one, id) in all.iter().zip(0_u64..) {
        let parent = nodes[one.under.index(nodes.len())].0;
        let mut style = sized(one.size[0], one.size[1]);
        style.flex_shrink = 0.0;
        if let Some([x, y]) = one.over {
            style.position = crate::taffy::prelude::Position::Absolute;
            (style.inset.left, style.inset.top) = (length(x), length(y));
        }
        let mut node = Node::new(style);
        if one.is_drawn {
            node = node.look(crate::Look::default());
        }
        if one.is_widget {
            node = node.id(WidgetId(id));
        }
        if one.says {
            let style = TextStyle {
                size: 10.0,
                line: 12.0,
                colour: crate::Rgba::rgb(0, 0, 0),
            };
            node = node.text("words", style);
        }
        nodes.push((ui.add(parent, node), parent));
    }
    (ui, nodes)
}

proptest! {
    #[test]
    fn prop_a_hit_is_the_last_box_painted_there_and_a_child_is_never_under_its_parent(
        all in vec(asked(), 0..10),
        at in [0.0..800.0_f32, 0.0..600.0_f32],
        zoom in 1..4_u16,
    ) {
        let (ui, nodes) = made(&all);
        let screen = Screen { size: (800 * u32::from(zoom), 600 * u32::from(zoom)), scale: f32::from(zoom) };
        let laid = layout(ui, &mut test_fonts(), screen).unwrap();
        prop_assert_eq!(laid.boxes.len(), all.len() + 1);
        prop_assert!(laid.boxes.is_sorted_by_key(|one| one.layer));
        prop_assert_eq!(laid.layers(), laid.boxes.iter().map(|one| one.layer + 1).max().unwrap());
        let place = |node: NodeId| laid.boxes.iter().position(|one| one.node == node).unwrap();
        for ((node, parent), one) in nodes.iter().skip(1).zip(&all) {
            prop_assert!(place(*node) > place(*parent));
            let rect = laid.rect(*node).unwrap();
            prop_assert!((rect.w - one.size[0]).abs() <= 1.0 && (rect.h - one.size[1]).abs() <= 1.0);
        }
        let physical = at.map(|own| own * f32::from(zoom));
        let shows = |one: &&crate::Placed| (one.look.is_some() || one.id.is_some()) && one.rect.contains(at, 0.0);
        let last = laid.boxes.iter().rfind(shows);
        prop_assert_eq!(laid.covers(physical), last.is_some());
        prop_assert_eq!(laid.hit(physical), last.and_then(|one| one.id));
    }
}
