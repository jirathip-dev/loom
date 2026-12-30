use super::*;
use crate::{Placed, Pointer, WidgetId};

mod props;

const TINTS: Tints = Tints {
    paper: 0x00fa_f0e0,
    shade: 0x00e0_d0c0,
    seam: 0x00c0_b080,
    lit: 0x00e8_a840,
    shadow: 0x0020_1408,
};

fn drawn(size: (u32, u32), draw: impl FnOnce(&mut Paper<char>)) -> Sheet<char> {
    drawn_again(&mut Spots::default(), size, draw)
}

fn drawn_again<S: Copy + Ord>(
    known: &mut Spots<S>,
    size: (u32, u32),
    draw: impl FnOnce(&mut Paper<S>),
) -> Sheet<S> {
    drawn_over(known, size, [1000.0, 500.0], draw)
}

fn drawn_over<S: Copy + Ord>(
    known: &mut Spots<S>,
    size: (u32, u32),
    least: [f32; 2],
    draw: impl FnOnce(&mut Paper<S>),
) -> Sheet<S> {
    let block = include_bytes!("../../tests/fixtures/block.ttf").to_vec();
    let mut fonts = Fonts::new([block]);
    let pictures = BTreeMap::from([("pear", [0.0, 0.0, 0.5, 0.5])]);
    let mut paper = Paper::new((&mut fonts, &pictures), known, TINTS, size, least);
    draw(&mut paper);
    let Ok(sheet) = paper.finish() else {
        unreachable!("fixed places can be laid out");
    };
    sheet
}

fn looks(sheet: &Sheet<char>) -> Vec<(Placed, Look)> {
    let boxes = sheet.laid().boxes.iter();
    boxes.filter_map(|one| Some((*one, one.look?))).collect()
}

#[test]
fn a_paper_fits_the_same_things_on_any_screen() {
    for (size, wide, tall) in [
        ((1000, 500), 1000.0, 500.0),
        ((2000, 1000), 1000.0, 500.0),
        ((2000, 500), 2000.0, 500.0),
        ((500, 1000), 1000.0, 2000.0),
    ] {
        drawn(size, |paper| {
            assert_eq!([paper.wide, paper.tall].map(f32::round), [wide, tall]);
        });
    }
}

#[test]
fn a_press_gives_the_spot_under_it_in_pixels() {
    let sheet = drawn((2000, 1000), |paper| {
        paper.card([0.0, 0.0, 400.0, 400.0]);
        paper.key([10.0, 10.0, 100.0, 50.0], false, Some('a'));
        paper.key([10.0, 100.0, 100.0, 50.0], true, Some('b'));
        paper.key([10.0, 200.0, 100.0, 50.0], false, None);
    });
    assert_eq!(sheet.hit([100.0, 60.0]), Some('a'));
    assert_eq!(sheet.hit([100.0, 260.0]), Some('b'));
    assert_eq!(sheet.hit([100.0, 460.0]), None);
    assert_eq!(sheet.hit([700.0, 700.0]), None);
    assert_eq!(sheet.hit([1900.0, 900.0]), None);
}

#[test]
fn a_key_is_exactly_where_it_is_told_however_small_its_numbers() {
    let keys = [
        ('a', [2.0, 2.0, 0.4, 0.4]),
        ('b', [2.4, 2.0, 0.4, 0.4]),
        ('c', [3.3, 4.7, 1.5, 0.25]),
        ('d', [15.5, 8.5, 0.5, 0.5]),
    ];
    let sheet = drawn_over(&mut Spots::default(), (1920, 1080), [16.0, 9.0], |paper| {
        for (spot, rect) in keys {
            paper.key(rect, true, Some(spot));
        }
    });
    let placed = looks(&sheet).into_iter().map(|(placed, _)| placed.rect);
    let placed: Vec<_> = placed
        .map(|rect| [rect.x, rect.y, rect.w, rect.h])
        .collect();
    assert_eq!(placed, keys.map(|(_, rect)| rect));
    for (spot, rect) in keys {
        let [x, y, w, h] = rect.map(|n| n * 120.0);
        let [across, down] = [x + w * 0.5, y + h * 0.5];
        for within in [
            [across, down],
            [x + 1.0, down],
            [x + w - 1.0, down],
            [across, y + 1.0],
            [across, y + h - 1.0],
        ] {
            assert_eq!(sheet.hit(within), Some(spot), "{within:?}");
        }
        for beyond in [[across, y - 1.0], [across, y + h + 1.0]] {
            assert_eq!(sheet.hit(beyond), None, "{beyond:?}");
        }
    }
}

#[test]
fn a_click_is_a_press_and_a_release_on_one_spot_whatever_else_comes_and_goes() {
    let mut known = Spots::default();
    let mut keys = |spots: [Option<char>; 3]| {
        drawn_again(&mut known, (1000, 500), |paper| {
            for (spot, y) in spots.into_iter().zip([0.0, 100.0, 200.0]) {
                paper.key([0.0, y, 100.0, 50.0], false, spot);
            }
        })
    };
    let all = keys([Some('a'), Some('b'), Some('c')]);
    let without_a = keys([None, Some('b'), Some('c')]);
    let [on_a, on_b] = [[50.0, 25.0], [50.0, 125.0]];

    let mut pointer = Pointer::new();
    assert_eq!(all.click(&mut pointer, Some(on_a), true), None);
    let other = without_a.click(&mut pointer, Some(on_b), false);
    assert_eq!(other, None, "pressed on a, let go on b");

    assert_eq!(all.click(&mut pointer, Some(on_b), true), None);
    let held = without_a.click(&mut pointer, Some(on_a), true);
    assert_eq!(held, None, "dragged off b while it is held");
    assert_eq!(all.click(&mut pointer, Some(on_b), true), None);
    let same = without_a.click(&mut pointer, Some(on_b), false);
    assert_eq!(same, Some('b'), "pressed and let go on b");
    assert_eq!(all.click(&mut pointer, Some(on_b), false), None, "once");
    assert!(pointer.over_hud());

    assert_eq!(all.click(&mut pointer, None, true), None);
    assert!(!pointer.over_hud());
    assert_eq!(all.click(&mut pointer, Some(on_b), true), None);
    let slid = all.click(&mut pointer, Some(on_b), false);
    assert_eq!(slid, None, "pressed off the paper");

    assert_eq!(all.click(&mut pointer, Some(on_b), true), None);
    assert_eq!(all.click(&mut pointer, None, false), None);
    let late = all.click(&mut pointer, Some(on_b), false);
    assert_eq!(late, None, "let go off the paper");
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Shop {
    Buy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Settings {
    Reset,
}

fn one_key<S: Copy + Ord>(known: &mut Spots<S>, spot: S) -> Sheet<S> {
    drawn_again(known, (1000, 500), |paper| {
        paper.key([0.0, 0.0, 100.0, 50.0], false, Some(spot));
    })
}

#[test]
fn a_press_on_one_screen_is_no_click_on_another() {
    let (mut in_shop, mut in_settings) = (Spots::default(), Spots::default());
    let shop = one_key(&mut in_shop, Shop::Buy);
    let settings = one_key(&mut in_settings, Settings::Reset);
    let at = Some([50.0, 25.0]);

    let mut pointer = Pointer::new();
    assert_eq!(shop.click(&mut pointer, at, true), None);
    assert_eq!(settings.click(&mut pointer, at, false), None);

    assert_eq!(shop.click(&mut pointer, at, true), None);
    let shop = one_key(&mut in_shop, Shop::Buy);
    assert_eq!(shop.click(&mut pointer, at, false), Some(Shop::Buy));
}

#[test]
fn a_key_is_no_widget_of_a_caller_whatever_number_the_caller_gave_it() {
    let mut known = Spots::default();
    let sheet = one_key(&mut known, Shop::Buy);
    let of_key = known.id(Shop::Buy);
    let at = Some([50.0, 25.0]);
    for id in [of_key, 0, 1, 1 << 63, (1 << 63) + of_key, u64::MAX].map(WidgetId) {
        let mut ui = Ui::new(Theme::cozy(), Style::default());
        let node = Node::new(style([0.0, 0.0, 100.0, 50.0])).id(id);
        ui.add(ui.root(), node);
        let screen = Screen {
            size: (1000, 500),
            scale: 1.0,
        };
        let Ok(named) = layout(ui, &mut Fonts::new([]), screen) else {
            unreachable!("one box can be laid out");
        };

        let mut pointer = Pointer::new();
        assert_eq!(pointer.update(&named, at, true), None);
        assert_eq!(pointer.held(), Some(id));
        assert_eq!(sheet.click(&mut pointer, at, false), None, "{id:?} to key");

        assert_eq!(sheet.click(&mut pointer, at, true), None);
        assert_eq!([pointer.hot(), pointer.held()], [None; 2]);
        assert_eq!(pointer.update(&named, at, false), None, "key to {id:?}");
        assert_eq!(sheet.click(&mut pointer, at, false), None, "forgotten");

        assert_eq!(pointer.update(&named, at, true), None);
        assert_eq!(pointer.update(&named, at, false), Some(id));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct SameHash(u8);

impl std::hash::Hash for SameHash {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        state.write_u8(0);
    }
}

#[test]
fn spots_with_one_hash_are_still_two_widgets() {
    let sheet = drawn_again(&mut Spots::default(), (1000, 500), |paper| {
        paper.key([0.0, 0.0, 100.0, 50.0], false, Some(SameHash(1)));
        paper.key([0.0, 100.0, 100.0, 50.0], false, Some(SameHash(2)));
    });
    let [first, second] = [[50.0, 25.0], [50.0, 125.0]];
    assert_eq!(sheet.hit(first), Some(SameHash(1)));
    assert_eq!(sheet.hit(second), Some(SameHash(2)));
    let mut pointer = Pointer::new();
    assert_eq!(sheet.click(&mut pointer, Some(first), true), None);
    assert_eq!(sheet.click(&mut pointer, Some(second), false), None);
}

const SEAM: Rgba = Rgba::rgb(0xc0, 0xb0, 0x80);

fn soft(alpha: u8) -> Shadow {
    Shadow {
        offset: [0.0, 4.0],
        blur: 12.0,
        colour: Rgba([0x20, 0x14, 0x08, alpha]),
    }
}

#[test]
fn a_card_a_pill_and_a_plain_box_have_their_own_looks() {
    let sheet = drawn((1000, 500), |paper| {
        paper.card([1.0, 2.0, 30.0, 40.0]);
        paper.pill([1.0, 2.0, 30.0, 20.0], 0x0001_0203, 99);
        paper.fill([1.0, 2.0, 30.0, 20.0], 0x0001_0203, 98, 7.0);
    });
    let all = looks(&sheet);
    let looks: Vec<_> = all.iter().map(|(_, look)| *look).collect();
    let card = Look {
        fill: Rgba([0xfa, 0xf0, 0xe0, 244]),
        radius: 16.0,
        shadow: soft(90),
        stitch: Some(Stitch {
            inset: 6.0,
            dash: 6.0,
            width: 1.6,
            colour: SEAM,
        }),
        ..Look::default()
    };
    let pill = Look {
        fill: Rgba([1, 2, 3, 99]),
        radius: 10.0,
        shadow: soft(60),
        ..Look::default()
    };
    let plain = Look {
        fill: Rgba([1, 2, 3, 98]),
        radius: 7.0,
        ..Look::default()
    };
    assert_eq!(looks, [card, pill, plain]);
    let first = all.first().map(|(placed, _)| placed.rect);
    assert_eq!(first.map(|rect| [rect.x, rect.h]), Some([1.0, 40.0]));
}

#[test]
fn a_key_shows_whether_it_is_lit_and_a_missing_picture_is_left_out() {
    let sheet = drawn((1000, 500), |paper| {
        paper.key([1.0, 2.0, 30.0, 20.0], false, None);
        paper.key([1.0, 2.0, 30.0, 20.0], true, None);
        paper.picture([1.0, 2.0, 30.0], "pear");
        paper.picture([1.0, 2.0, 30.0], "quince");
    });
    let all = looks(&sheet);
    let looks: Vec<_> = all.iter().map(|(_, look)| *look).collect();
    let dull = Look {
        fill: Rgba([0xe0, 0xd0, 0xc0, 215]),
        radius: 12.0,
        border: SEAM,
        border_width: 1.2,
        shadow: soft(45),
        ..Look::default()
    };
    let lit = Look {
        fill: Rgba([0xfa, 0xf0, 0xe0, 250]),
        border: Rgba::rgb(0xe8, 0xa8, 0x40),
        border_width: 3.0,
        shadow: soft(90),
        ..dull
    };
    let pear = Look {
        fill: Rgba::rgb(255, 255, 255),
        skin: Some(Slice {
            uv: [0.0, 0.0, 0.5, 0.5],
            margin: [0.0; 2],
            inset: 0.0,
        }),
        ..Look::default()
    };
    assert_eq!(looks, [dull, lit, pear]);
    let last = all.last().map(|(placed, _)| placed.rect);
    assert_eq!(last.map(|rect| [rect.w, rect.h]), Some([30.0, 30.0]));
}

#[test]
fn words_start_end_and_centre_where_they_are_told_and_prose_wraps() {
    let mut wide = 0.0;
    let sheet = drawn((1000, 500), |paper| {
        wide = paper.width(20.0, "aaaa");
        paper.words([300.0, 10.0], 20.0, 0, "aaaa");
        paper.middle([300.0, 40.0], 20.0, 0, "aaaa");
        paper.right([300.0, 70.0], 20.0, 0, "aaaa");
        paper.prose([300.0, 100.0, 70.0], 20.0, 0, "aaaa aaaa");
    });
    assert!((40.0..70.0).contains(&wide), "two words need two lines");
    let line = [wide, 20.0 * 1.28 + 2.0];
    let there = [
        ([300.0, 10.0], line),
        ([300.0 - wide * 0.5, 40.0], line),
        ([300.0 - wide, 70.0], line),
        ([300.0, 100.0], [70.0, 2.0 * 20.0 * 1.42 + 2.0]),
    ];
    let texts = sheet.laid().texts.iter().map(|text| text.rect);
    let texts: Vec<_> = texts.map(|rect| [rect.x, rect.y, rect.w, rect.h]).collect();
    assert_eq!(texts.len(), there.len());
    for (text, ([x, y], [w, h])) in texts.iter().zip(there) {
        let off = text.iter().zip([x, y, w, h]).map(|(a, b)| (a - b).abs());
        assert!(off.fold(0.0, f32::max) < 0.001, "{text:?}");
    }
}

#[test]
fn glyphs_lie_where_they_are_told_whichever_way_they_are_read() {
    let least = [16.0, 9.0];
    for (size, words) in SIZES
        .into_iter()
        .flat_map(|size| ["aaaa aa", "\u{200f}aaaa aa"].map(|words| (size, words)))
    {
        let mut wide = 0.0;
        let sheet = drawn_over(&mut Spots::<char>::default(), size, least, |paper| {
            wide = paper.width(0.3, words);
            paper.words([12.0, 1.0], 0.3, 0, words);
            paper.middle([12.0, 2.0], 0.3, 0, words);
            paper.right([12.0, 3.0], 0.3, 0, words);
        });
        let scale = sheet.laid().screen.scale();
        let texts = sheet.laid().texts.iter();
        let glyphs = texts.map(|one| {
            let runs = one.buffer.layout_runs();
            let ends = runs.flat_map(|run| run.glyphs.iter().map(|one| (one.x, one.x + one.w)));
            let (from, to) = ends.fold((f32::MAX, f32::MIN), |(from, to), (left, right)| {
                (from.min(left), to.max(right))
            });
            [from, to].map(|x| one.rect.x + x / scale)
        });
        let glyphs: Vec<_> = glyphs.collect();
        assert!(wide > 0.5, "{words:?} at {size:?}: {wide}");
        let want = [12.0, 12.0 - wide * 0.5, 12.0 - wide].map(|x| [x, x + wide]);
        assert_eq!(glyphs.len(), want.len());
        for (got, want) in glyphs.iter().flatten().zip(want.iter().flatten()) {
            let off = (got - want).abs();
            assert!(off < 0.0001, "{words:?} at {size:?}: {glyphs:?}");
        }
    }
}

#[test]
fn prose_read_from_the_right_starts_where_its_width_ends() {
    for size in SIZES {
        let sheet = drawn(size, |paper| {
            paper.prose([300.0, 100.0, 70.0], 20.0, 0, "\u{200f}aaaa aaaa");
        });
        let edge = 70.0 * sheet.laid().screen.scale();
        let texts = sheet.laid().texts.iter();
        let runs = texts.flat_map(|one| one.buffer.layout_runs());
        let ends = runs.map(|run| {
            let ends = run.glyphs.iter().map(|one| one.x + one.w);
            ends.fold(f32::MIN, f32::max)
        });
        let ends: Vec<_> = ends.collect();
        assert_eq!(ends.len(), 2, "{size:?}");
        let there = ends.iter().all(|end| (end - edge).abs() < 0.01);
        assert!(there, "{size:?}: {ends:?} for {edge}");
    }
}

const SIZES: [(u32, u32); 8] = [
    (1000, 500),
    (2000, 1000),
    (3000, 1500),
    (1440, 720),
    (1250, 625),
    (1366, 768),
    (1111, 777),
    (777, 390),
];

fn lines(sheet: &Sheet<char>) -> usize {
    let texts = sheet.laid().texts.iter();
    texts.flat_map(|one| one.buffer.layout_runs()).count()
}

#[test]
fn prose_that_just_fits_is_as_tall_as_its_lines_at_every_scale() {
    for pixels in 500..2500 {
        let sheet = drawn((pixels, pixels), |paper| {
            paper.prose([0.0, 0.0, 106.0], 20.0, 0, "aaa aaa");
        });
        let tall = sheet.laid().texts.first().map(|one| one.rect.h);
        let want = if lines(&sheet) == 1 { 30.4 } else { 58.8 };
        let off = tall.map_or(want, |tall| (tall - want).abs());
        assert!(off < 0.001, "{pixels} pixels: {tall:?}");
    }
}

#[test]
fn words_stay_on_one_line_at_every_scale() {
    let long = "aaaa aa a aaaaaa ".repeat(5);
    for size in SIZES {
        for end in 1..long.len() {
            let words = long.get(..end).unwrap_or_default();
            let sheet = drawn(size, |paper| paper.words([7.3, 9.1], 17.0, 0, words));
            assert_eq!(lines(&sheet), 1, "{words:?} at {size:?}");
        }
    }
}

#[test]
fn prose_has_the_lines_it_was_measured_for_at_every_width_place_and_scale() {
    let words = "aaaa aaaa aa aaaaaa";
    let mut seen = std::collections::BTreeSet::new();
    let all = (0_u16..500).flat_map(|step| SIZES.map(|size| (step, size)));
    for (step, size) in all {
        let wide = 40.0 + f32::from(step) * 0.5;
        let sheet = drawn(size, |paper| {
            paper.prose([10.3 + wide, 10.0, wide], 20.0, 0, words);
        });
        let texts = sheet.laid().texts.iter();
        let runs = texts.flat_map(|one| one.buffer.layout_runs());
        let ends: Vec<_> = runs
            .map(|run| {
                let mut glyphs = run.glyphs.iter().rev();
                let last = glyphs.find(|one| run.text.get(one.start..one.end) != Some(" "));
                last.map_or(0.0, |glyph| glyph.x + glyph.w)
            })
            .collect();
        let lines = ends.iter().fold(0.0, |lines, _| lines + 1.0);
        let tall = sheet.laid().texts.first().map_or(0.0, |one| one.rect.h);
        let off: f32 = tall - 2.0 - lines * 20.0 * PROSE_LINE;
        assert!(off.abs() < 0.001, "{wide} at {size:?}: {tall} for {ends:?}");
        let edge = wide * sheet.laid().screen.scale() + 0.001;
        let within = ends.iter().all(|end| *end <= edge);
        assert!(within, "{wide} at {size:?}: {ends:?}");
        seen.insert(ends.len());
    }
    assert!(seen.len() > 2, "{seen:?}");
}

#[test]
fn prose_one_unit_too_narrow_for_two_words_puts_them_on_two_lines() {
    for (wide, want) in [(137.0, 2), (138.0, 1)] {
        let sheet = drawn((1000, 500), |paper| {
            assert_eq!(paper.width(20.0, "aaaa aaaa").round(), 138.0);
            paper.prose([300.0, 100.0, wide], 20.0, 0, "aaaa aaaa");
        });
        assert_eq!(lines(&sheet), want, "{wide}");
    }
}
