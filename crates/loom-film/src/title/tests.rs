use super::*;
use glam::Vec4;

const FILM: (u32, u32) = (8, 6);
const GREY: u8 = 100;

fn title(size: (u32, u32), texel: [u8; 4]) -> Title {
    let count = index(size.0 * size.1);
    let Some(title) = Title::new(size, [texel].repeat(count).concat()) else {
        unreachable!("it has all its pixels")
    };
    Title { fade: 0.0, ..title }
}

fn seen(title: &Title, secs: f64) -> Vec<[u8; 4]> {
    let mut film = vec![GREY; index(FILM.0 * FILM.1 * 4)];
    title.laid(FILM).over(&mut film, secs);
    film.as_chunks::<4>().0.to_vec()
}

fn covered(title: &Title) -> Vec<String> {
    let mark = |texel: &[u8; 4]| {
        if texel.starts_with(&[GREY; 3]) {
            '.'
        } else {
            '#'
        }
    };
    let seen = seen(title, 0.0);
    let rows = seen.chunks(index(FILM.0));
    rows.map(|row| row.iter().map(mark).collect()).collect()
}

#[test]
fn a_picture_needs_every_pixel_and_no_more() {
    for (size, bytes, good) in [
        ((2, 2), 16, true),
        ((2, 2), 15, false),
        ((2, 2), 20, false),
        ((0, 2), 0, false),
        ((u32::MAX, u32::MAX), 4, false),
    ] {
        assert_eq!(Title::new(size, vec![0; bytes]).is_some(), good);
    }
}

#[test]
fn it_lies_with_its_middle_where_it_is_put() {
    let mut title = title((2, 1), [255; 4]);
    title.width = 0.5;
    let clear = "........";
    let across = [clear, clear, "..####..", "..####..", clear, clear];
    assert_eq!(covered(&title), across);
    title.at = [0.0, 1.0];
    let corner = [clear, clear, clear, clear, clear, "##......"];
    assert_eq!(covered(&title), corner, "what is outside is left out");
    for far in [9.0, f32::MAX, f32::INFINITY] {
        for at in [[far, 0.5], [-far, 0.5], [0.5, far], [0.5, -far]] {
            title.at = at;
            assert_eq!(covered(&title), [clear; 6], "{at:?}");
        }
    }
}

#[test]
fn it_goes_over_each_side_a_pixel_at_a_time() {
    let mut title = title((2, 2), [255; 4]);
    title.width = 0.25;
    let seen = |at: [f32; 2]| {
        let marks = Title {
            at,
            ..title.clone()
        };
        covered(&marks).concat().matches('#').count()
    };
    for (across, columns) in [(-1.0, 0), (0.0, 1), (1.0, 2), (7.0, 2), (8.0, 1), (9.0, 0)] {
        assert_eq!(seen([across / 8.0, 0.5]), columns * 2, "column {across}");
    }
    for (down, rows) in [(-1.0, 0), (0.0, 1), (1.0, 2), (5.0, 2), (6.0, 1), (7.0, 0)] {
        assert_eq!(seen([0.5, down / 6.0]), rows * 2, "row {down}");
    }
}

#[test]
fn it_is_never_larger_than_the_film_and_keeps_its_shape() {
    let mut tall = title((1, 2), [255; 4]);
    tall.width = 1.0;
    assert_eq!(covered(&tall), ["...###.."; 6]);
    let mut wide = title((8, 6), [255; 4]);
    for width in [1.0, 5.0] {
        wide.width = width;
        assert_eq!(covered(&wide), ["########"; 6]);
    }
}

#[test]
fn it_covers_by_its_alpha_and_leaves_the_films_own() {
    let mut half = title((2, 2), [200, 100, 0, 51]);
    half.width = 1.0;
    let middle = seen(&half, 0.0).get(index(FILM.0 * 3 + 4)).copied();
    assert_eq!(middle, Some([120, 100, 80, GREY]));
    let clear = title((2, 2), [255, 255, 255, 0]);
    assert_eq!(seen(&clear, 0.0), [[GREY; 4]; 48]);
    let light = [[-0.5, 0.1, 9.0]; 48];
    let mut under = light;
    clear.laid(FILM).over_light(&mut under, 0.0);
    assert_eq!(under, light, "every bit of what it does not touch");
}

#[test]
fn it_shows_only_in_its_stretch_and_fades_at_both_ends() {
    let mut title = title((8, 6), [200, 200, 200, 255]);
    (title.width, title.from, title.until) = (1.0, 1.0, 3.0);
    let red = |title: &Title, secs| {
        let seen = seen(title, secs);
        seen.first().map(|[red, ..]| *red)
    };
    for (secs, want) in [(0.9, 100), (1.0, 200), (2.9, 200), (3.0, 100)] {
        assert_eq!(red(&title, secs), Some(want), "at {secs}");
    }
    title.fade = 0.5;
    for (secs, want) in [(1.0, 100), (1.25, 150), (1.5, 200), (2.5, 200), (2.75, 150)] {
        assert_eq!(red(&title, secs), Some(want), "at {secs}");
    }
}

#[test]
fn it_comes_and_goes_on_its_frame_late_in_a_long_film() {
    let second = |frame: u32| 131_072.0 + f64::from(frame) / 120.0;
    let mut title = title((8, 6), [200, 200, 200, 255]);
    (title.width, title.from, title.until) = (1.0, second(1), second(2));
    let shows = |frame| seen(&title, second(frame)).concat().contains(&200);
    assert_eq!([0, 1, 2, 3].map(shows), [false, true, false, false]);
}

#[test]
fn a_smaller_copy_is_the_mean_of_what_it_covers() {
    let texels = [
        [255, 0, 0, 255],
        [0, 255, 0, 0],
        [0, 0, 255, 255],
        [0, 0, 255, 255],
    ];
    let Some(title) = Title::new((4, 1), texels.concat()) else {
        unreachable!("it has all its pixels")
    };
    let scaled = title.scaled((2, 1));
    let want = [[127.5, 0.0, 0.0, 0.5], [0.0, 0.0, 255.0, 1.0]].map(Vec4::from);
    assert_eq!(scaled, want, "a clear texel gives no colour");
    let row = [Vec4::new(8.0, 4.0, 2.0, 1.0), Vec4::ZERO];
    let half = mean(&[(0, 0.5), (1, 0.5)], &row);
    assert_eq!(half.to_array(), [4.0, 2.0, 1.0, 0.5]);
    let Some(tall) = Title::new((1, 4), texels.concat()) else {
        unreachable!("it has all its pixels")
    };
    assert_eq!(tall.scaled((1, 2)), want, "down as across");
    let third = title.scaled((3, 1));
    let sum: f32 = third.iter().map(|texel| texel.w).sum();
    assert!((sum - 2.25).abs() < 1e-5, "{third:?}");
    let same = title.scaled((4, 1));
    assert_eq!(same.len(), 4);
    assert_eq!(same.first(), Some(&Vec4::new(255.0, 0.0, 0.0, 1.0)));
}
