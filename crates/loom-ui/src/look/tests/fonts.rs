use std::sync::Arc;

use super::TEST_FONT;
use crate::fontdb::{Database, FaceInfo, ID, Source, Stretch, Style};
use crate::{Fonts, Rgba, TextStyle};

const LATIN: char = '!';
const GREEK: char = '\u{370}';
const THAI: char = '\u{e01}';
const OF_A_SYSTEM: [&str; 3] = ["Noto Sans", "Menlo", "Segoe UI"];
const THAI_OF_A_SYSTEM: [&str; 3] = ["Noto Sans Thai", "Ayuthaya", "Leelawadee UI"];

type Table = ([u8; 4], Vec<u8>);

fn wide(units: impl IntoIterator<Item = u16>) -> Vec<u8> {
    units.into_iter().flat_map(u16::to_be_bytes).collect()
}

fn size(bytes: &[u8]) -> u16 {
    u16::try_from(bytes.len()).unwrap()
}

fn swap(table: &mut [u8], from: &[u8], to: &[u8]) {
    let at = table.windows(from.len()).position(|part| part == from);
    table[at.unwrap()..][..from.len()].copy_from_slice(to);
}

fn tables(font: &[u8]) -> Vec<Table> {
    let long = |at: usize| {
        let long = u32::from_be_bytes(font[at..at + 4].try_into().unwrap());
        usize::try_from(long).unwrap()
    };
    let count = usize::from(u16::from_be_bytes([font[4], font[5]]));
    let row = |at: usize| {
        let tag = font[at..at + 4].try_into().unwrap();
        (tag, font[long(at + 8)..][..long(at + 12)].to_vec())
    };
    (0..count).map(|nth| row(12 + 16 * nth)).collect()
}

fn join(mut tables: Vec<Table>) -> Vec<u8> {
    tables.sort_unstable();
    let count = tables.len();
    let mut font = TEST_FONT[..4].to_vec();
    font.extend(wide([u16::try_from(count).unwrap(), 128, 3, 32]));
    let mut at = 12 + 16 * count;
    for (tag, table) in &tables {
        font.extend(tag);
        for number in [0, at, table.len()] {
            font.extend(u32::try_from(number).unwrap().to_be_bytes());
        }
        at += table.len();
    }
    font.extend(tables.into_iter().flat_map(|(_, table)| table));
    font
}

fn font(name: &str, weight: u16, first: char) -> Vec<u8> {
    let first = u16::try_from(u32::from(first)).unwrap();
    let letters = |first: u16| wide([0x20, first + 93, 0xffff, 0, 0x20, first, 0xffff]);
    let mut made = tables(TEST_FONT);
    for (tag, table) in &mut made {
        match &*tag {
            b"OS/2" => table[4..6].copy_from_slice(&weight.to_be_bytes()),
            b"cmap" => swap(table, &letters(0x21), &letters(first)),
            b"name" => {
                let text = wide(name.encode_utf16());
                let row = |id| [3, 1, 0x409, id, size(&text), 0];
                *table = wide([0, 2, 30].into_iter().chain(row(1)).chain(row(6)));
                table.extend(text);
            }
            _ => {}
        }
    }
    join(made)
}

fn variable([least, usual, most]: [u16; 3]) -> Vec<u8> {
    let mut axes = wide([1, 0, 16, 2, 1, 20, 0, 8]);
    axes.extend(b"wght");
    axes.extend(wide([least, 0, usual, 0, most, 0, 0, 256]));
    let mut made = tables(TEST_FONT);
    made.push((*b"fvar", axes));
    join(made)
}

fn face(family: &str, shown: &str, weight: u16) -> FaceInfo {
    let mut db = Database::new();
    db.load_font_data(font(family, weight, LATIN));
    FaceInfo {
        id: ID::dummy(),
        post_script_name: shown.to_owned(),
        ..db.faces().next().unwrap().clone()
    }
}

fn own(shown: &str, weight: u16) -> FaceInfo {
    face("Own", shown, weight)
}

fn system() -> [FaceInfo; 3] {
    OF_A_SYSTEM.map(|name| face(name, "other", 400))
}

fn with(font: Vec<u8>, face: FaceInfo) -> FaceInfo {
    FaceInfo {
        source: Source::Binary(Arc::new(font)),
        ..face
    }
}

fn from_faces(faces: impl IntoIterator<Item = FaceInfo>) -> Fonts {
    let mut db = Database::new();
    for face in faces {
        db.push_face_info(face);
    }
    db.set_sans_serif_family("Own");
    Fonts::from_db(db)
}

fn drawn(fonts: &mut Fonts, text: &str) -> Vec<String> {
    let style = TextStyle {
        size: 16.0,
        line: 20.0,
        colour: Rgba::CLEAR,
    };
    let (buffer, _) = fonts.shape(text, style, 1.0, None).unwrap();
    let glyphs: Vec<_> = buffer
        .layout_runs()
        .flat_map(|run| run.glyphs.iter())
        .inspect(|glyph| assert_ne!(glyph.glyph_id, 0, "{text} has a letter of no font"))
        .map(|glyph| glyph.font_id)
        .collect();
    let mut names: Vec<_> = glyphs
        .into_iter()
        .map(|id| fonts.system.db().face(id).unwrap().post_script_name.clone())
        .collect();
    names.dedup();
    names
}

#[test]
fn bug_388_text_is_drawn_with_the_first_font_whatever_its_weight_and_the_others() {
    for weight in (50..=1000).step_by(50) {
        for other in (100..=900).step_by(100) {
            let mut fonts = vec![font("First", weight, LATIN)];
            fonts.extend(OF_A_SYSTEM.map(|name| font(name, other, LATIN)));
            fonts.push(font("Georgia", 400, LATIN));
            for loaded in 1..=fonts.len() {
                let mut fonts = Fonts::new(fonts[..loaded].to_vec());
                assert_eq!(fonts.faces(), loaded);
                let told = format!("{weight} with {other}, {loaded} loaded");
                assert_eq!(drawn(&mut fonts, "Hi there"), ["First"], "{told}");
            }
        }
    }
}

#[test]
fn bug_388_text_is_drawn_with_the_default_family_of_a_database_wherever_it_stands() {
    for weight in (100..=900).step_by(100) {
        for at in 0..3 {
            let mut faces = OF_A_SYSTEM.map(|name| face(name, name, 400)).to_vec();
            faces.insert(at, own("own", weight));
            assert_eq!(drawn(&mut from_faces(faces), "Hi"), ["own"], "{weight}");
        }
    }
}

#[test]
fn the_weight_of_the_default_family_nearest_to_normal_is_taken() {
    let cases: [(&[u16], &str); 11] = [
        (&[900, 400, 700], "400"),
        (&[300, 400, 500], "400"),
        (&[900, 700], "700"),
        (&[700, 900, 800], "700"),
        (&[100, 300], "300"),
        (&[100, 600], "600"),
        (&[100, 450], "450"),
        (&[300, 600], "300"),
        (&[300, 500], "500"),
        (&[500, 300], "500"),
        (&[200, 900], "200"),
    ];
    for (weights, want) in cases {
        let own = weights.iter().map(|&w| own(&w.to_string(), w));
        let mut fonts = from_faces(own.chain(system()));
        assert_eq!(drawn(&mut fonts, "Hi"), [want], "{weights:?}");
        assert_eq!(fonts.faces(), weights.len() + 3);
    }
}

#[test]
fn of_faces_as_near_to_normal_the_upright_one_of_normal_width_is_taken() {
    let plain = || own("plain", 700);
    let slanted = |style| FaceInfo {
        style,
        ..own("slanted", 700)
    };
    let narrow = |stretch| FaceInfo {
        stretch,
        ..own("narrow", 700)
    };
    for odd in [
        slanted(Style::Italic),
        slanted(Style::Oblique),
        narrow(Stretch::Condensed),
        narrow(Stretch::Expanded),
    ] {
        for faces in [[odd.clone(), plain()], [plain(), odd.clone()]] {
            assert_eq!(drawn(&mut from_faces(faces), "Hi"), ["plain"], "{odd:?}");
        }
        let mut alone = from_faces([odd.clone()].into_iter().chain(system()));
        assert_eq!(drawn(&mut alone, "Hi"), [odd.post_script_name]);
    }
}

#[test]
fn a_variable_font_is_as_near_to_normal_as_its_axis_reaches() {
    let axis = |shown, registered, range| with(variable(range), own(shown, registered));
    let cases = [
        (axis("axis", 200, [200, 200, 900]), 600, "axis"),
        (axis("axis", 900, [100, 900, 900]), 500, "axis"),
        (axis("axis", 400, [400, 400, 900]), 500, "axis"),
        (axis("axis", 900, [600, 900, 900]), 700, "axis"),
        (axis("axis", 900, [600, 900, 900]), 500, "still"),
        (axis("axis", 100, [100, 100, 300]), 600, "axis"),
        (axis("axis", 100, [100, 100, 200]), 500, "still"),
    ];
    for (axis, still, want) in cases {
        let told = format!("{} beside {still}", axis.weight.0);
        for faces in [
            [axis.clone(), own("still", still)],
            [own("still", still), axis],
        ] {
            let mut fonts = from_faces(faces.into_iter().chain(system()));
            assert_eq!(drawn(&mut fonts, "Hi"), [want], "{told}");
        }
    }
}

#[test]
fn letters_the_default_font_lacks_come_from_the_others_and_no_other_letters_do() {
    for weight in [100, 400, 700, 900] {
        let mut fonts = Fonts::new([
            font("First", weight, LATIN),
            font("Noto Sans", 400, LATIN),
            font("Menlo", 400, LATIN),
            font("Greek", 400, GREEK),
            font("Siams", 400, THAI),
        ]);
        for (text, want) in [
            ("Γεια", &["Greek"][..]),
            ("สวน", &["Siams"]),
            ("HiΓεια", &["First", "Greek"]),
            ("Hi สวน Hi", &["First", "Siams", "First"]),
        ] {
            assert_eq!(drawn(&mut fonts, text), want, "{text} at {weight}");
        }
    }
}

#[test]
fn a_bold_default_font_keeps_the_font_a_system_has_for_a_script() {
    let thai =
        |family, shown, weight| with(font(family, weight, THAI), face(family, shown, weight));
    for weight in [400, 900] {
        let known = THAI_OF_A_SYSTEM.map(|family| thai(family, "known", 400));
        let others = [thai("Any", "bold", 900), thai("Some", "normal", 400)];
        let faces = [own("own", weight)].into_iter().chain(others).chain(known);
        assert_eq!(drawn(&mut from_faces(faces), "สวน"), ["known"], "{weight}");
    }
}

#[test]
fn a_database_whose_default_family_reaches_normal_is_left_as_it_is() {
    let axis = variable([100, 900, 900]);
    for normal in [own("normal", 400), with(axis, own("axis", 900))] {
        let other = face("Other", "other", 700);
        let faces = [own("bold", 700), normal.clone(), other];
        let told = |face: &FaceInfo| (face.post_script_name.clone(), face.weight);
        let mut fonts = from_faces(faces.clone());
        let kept: Vec<_> = fonts.system.db().faces().map(told).collect();
        assert_eq!(kept, faces.each_ref().map(told));
        assert_eq!(drawn(&mut fonts, "Hi"), [normal.post_script_name]);
    }
}

#[test]
fn a_default_family_that_is_not_loaded_leaves_the_text_to_the_others() {
    let other = face("Other", "other", 700);
    assert_eq!(drawn(&mut from_faces([other]), "Hi"), ["other"]);
    assert_eq!(from_faces([]).faces(), 0);
}
