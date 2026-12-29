use crate::declared::{Place, declarations, inline_is_unshipped};
use crate::token::tokens;

#[test]
fn a_comment_a_string_or_a_character_hides_no_token() {
    for (source, expected) in [
        ("mod a; // mod b;", &["mod", "a", ";"][..]),
        ("mod/* /* mod b; */ */a/**/;", &["mod", "a", ";"]),
        ("//! mod b;\n/// mod c;\nmod a;", &["mod", "a", ";"]),
        ("mod a; // no end of line", &["mod", "a", ";"]),
        ("mod a; /* never closed", &["mod", "a", ";"]),
        (r#""// \" /*" a"#, &[r#""// \" /*""#, "a"]),
        (r#"b"/*" a"#, &["b", r#""/*""#, "a"]),
        (r##"r#"" // "# a"##, &[r##"r#"" // "#"##, "a"]),
        (r#"r"\" a"#, &[r#"r"\""#, "a"]),
        (r###"br##""#"## a"###, &[r###"br##""#"##"###, "a"]),
        (r#"'"' a '"'"#, &[r#"'"'"#, "a", r#"'"'"#]),
        (r"'\'' a '\\' b", &[r"'\''", "a", r"'\\'", "b"]),
        ("'é' <'a> 'b' /", &["'é'", "<", "'", "a", ">", "'b'", "/"]),
        ("mod r#a; r #", &["mod", "r#a", ";", "r", "#"]),
        ("\"never closed", &["\"never closed"]),
        ("", &[]),
    ] {
        assert_eq!(tokens(source), expected, "{source}");
    }
}

#[test]
fn a_module_is_unshipped_when_each_of_its_declarations_is() {
    let unshipped = |source: &str| {
        let mut all = declarations(source);
        all.retain(|one| one.name == "a" && one.has_own_file);
        !all.is_empty() && all.iter().all(|one| !one.ships)
    };
    for source in [
        "#[cfg(kani)] mod a;",
        "#[cfg(kani)]\nmod a; // proofs",
        "#[cfg(kani)] // proofs\nmod a;",
        "#[cfg(kani)]\n\n/* proofs */ mod /* */ a /* */ ;",
        "#[cfg(kani)]\n#[allow(dead_code)]\nmod a;",
        "#[allow(dead_code, reason = \"]\")]\n#[cfg(kani)]\nmod a;",
        "/// Proofs.\n#[cfg( any( test , kani ) )]\npub(in crate::b) mod a;",
        "#[cfg(kani)] pub mod a;",
        "#[cfg(kani)] pub(crate) mod r#a;",
        "#[cfg(kani)] mod a; #[cfg(test)] mod a;",
        "#[cfg(kani)] mod a; // mod a;\n/* mod a; */ const A: &str = \"mod a;\";",
    ] {
        assert!(unshipped(source), "{source}");
    }
    for source in [
        "",
        "// #[cfg(kani)] mod a;",
        "/* #[cfg(kani)] mod a; */",
        "const A: &str = \"#[cfg(kani)] mod a;\";",
        "#[cfg(kani)] mod b;",
        "#[cfg(kani)] mod a {}",
        "mod a;",
        "/* #[cfg(kani)] */ mod a;",
        "// #[cfg(kani)]\nmod a;",
        "#[doc = \"#[cfg(kani)]\"] mod a;",
        "#![cfg(kani)]\nmod a;",
        "#[cfg(kani)] mod b; mod a;",
        "#[cfg(kani)] use b; pub mod a;",
        "#[cfg_attr(test, cfg(kani))] mod a;",
        "#[cfg(not(kani))] mod a;",
        "#[cfg(any(kani, unix))] mod a;",
        "#[cfg(kani)] mod a; #[cfg(not(kani))] mod a;",
        "#[cfg(kani)] mod a;\n#[cfg(not(kani))]\npub mod a; // also available to callers",
        "#[cfg(kani)] mod a;\n#[cfg(not(kani))]\npub mod a; /* also */",
        "#[cfg(kani)] mod a;\n#[cfg(not(kani))]\npub mod a /* also */ ;",
        "#[cfg(kani)] mod a;\n#[cfg(not(kani))]\npub mod\na\n;",
        "#[cfg(kani)] mod a;\n#[cfg(not(kani))] pub(crate) mod r#a;",
        "#[cfg(kani)] mod a; use b::{c}; mod a;",
        "macro! { mod a; } #[cfg(kani)] mod a;",
    ] {
        assert!(!unshipped(source), "{source}");
    }
}

#[test]
fn a_module_says_where_its_file_is() {
    use Place::{ByName, ByPath, Unfollowed};
    let by_path = |path: &str| ByPath(path.to_owned());
    for (source, place, within) in [
        ("mod a;", ByName, &[][..]),
        ("// #[path = \"b.rs\"]\nmod a;", ByName, &[]),
        ("#[doc = \"path = \"] mod a;", ByName, &[]),
        ("#[path = \"../b.rs\"] mod a;", by_path("../b.rs"), &[]),
        ("#[r#path=r\"b.rs\"] pub mod a;", by_path("b.rs"), &[]),
        (
            r##"#[path=r#"b"#] #[cfg(unix)] mod r#a;"##,
            by_path("b"),
            &[],
        ),
        ("mod b { fn c() {} mod d { mod a; } }", ByName, &["b", "d"]),
        (r#"mod b { #[path = "c"] mod a; }"#, by_path("c"), &["b"]),
        ("mod b { mod c {} } mod d; mod a;", ByName, &[]),
        ("fn b() { !(1 == 2) } mod a;", ByName, &[]),
        ("m!(b); mod a;", ByName, &[]),
        ("#[path = \"c\"] mod b { mod a; }", Unfollowed, &["b"]),
        ("#[path = \"\\u{62}.rs\"] mod a;", Unfollowed, &[]),
        ("#[path = concat!(\"b\", \".rs\")] mod a;", Unfollowed, &[]),
        (r#"#[path = "b"] #[path = "c"] mod a;"#, Unfollowed, &[]),
        ("#[cfg_attr(unix, path = \"b.rs\")] mod a;", Unfollowed, &[]),
        (r#"#[cfg_attr(a, r#path = "b")] mod a;"#, Unfollowed, &[]),
        ("m! { mod a; }", Unfollowed, &[]),
        ("m!(b, { mod a; });", Unfollowed, &[]),
        ("macro_rules! m { () => { mod a; } }", Unfollowed, &[]),
        ("macro_rules! m { ($a:tt) => { mod $a; } }", Unfollowed, &[]),
    ] {
        let mut all = declarations(source);
        all.retain(|one| one.name == "a" && one.has_own_file);
        assert_eq!(all.len(), 1, "{source}");
        assert_eq!(all[0].place, place, "{source}");
        assert_eq!(all[0].within, within, "{source}");
        assert!(all[0].ships, "{source}");
    }
}

#[test]
fn a_file_taken_in_by_include_is_a_declaration_too() {
    for (source, ships) in [
        ("include!(\"b.rs\");", &[true][..]),
        ("std :: include ! [\"b.rs\"];", &[true]),
        ("const A: u8 = include!{concat!(\"b\", \".rs\")};", &[true]),
        ("#[cfg(test)] include!(\"b.rs\");", &[false]),
        ("#[cfg(kani)] mod b { include!(\"b.rs\"); }", &[false]),
        ("// include!(\"b.rs\");\ninclude_str!(\"b.rs\");", &[]),
        ("if include != b {}", &[]),
    ] {
        let mut all = declarations(source);
        all.retain(|one| one.has_own_file);
        let found: Vec<bool> = all.iter().map(|one| one.ships).collect();
        assert_eq!(found, ships, "{source}");
        assert!(all.iter().all(|one| one.place == Place::Unfollowed));
    }
}

#[test]
fn a_module_in_an_unshipped_one_is_unshipped() {
    let ships = |source: &str| declarations(source).pop().unwrap().ships;
    assert!(!ships("#[cfg(test)] mod b { mod c { mod a; } }"));
    assert!(!inline_is_unshipped("#[cfg(kani)] mod a; mod b {}", "a"));
    assert!(inline_is_unshipped("#[cfg(kani)] mod a {} mod b {}", "a"));
    assert!(!inline_is_unshipped("#[cfg(kani)] mod a {} mod a {}", "a"));
    assert!(ships("#[cfg(test)] mod b {} mod a;"));
    assert!(ships("#[cfg(test)] fn b() {} mod c { mod a; }"));
}
