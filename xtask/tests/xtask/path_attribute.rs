pub fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn after_block_comment(text: &str) -> &str {
    let mut depth = 0;
    let mut rest = text;
    loop {
        if let Some(inside) = rest.strip_prefix("/*") {
            depth += 1;
            rest = inside;
        } else if let Some(outside) = rest.strip_prefix("*/") {
            depth -= 1;
            rest = outside;
            if depth == 0 {
                return rest;
            }
        } else {
            let mut chars = rest.chars();
            if chars.next().is_none() {
                return rest;
            }
            rest = chars.as_str();
        }
    }
}

pub fn next_token(mut text: &str) -> &str {
    loop {
        text =
            text.trim_start_matches(|c: char| c.is_whitespace() || "\u{200e}\u{200f}".contains(c));
        if text.starts_with("//") {
            text = text.split_once('\n').map_or("", |(_, next)| next);
        } else if text.starts_with("/*") {
            text = after_block_comment(text);
        } else {
            return text;
        }
    }
}

fn is_given_a_string(after: &str) -> bool {
    next_token(after)
        .strip_prefix('=')
        .map(next_token)
        .is_some_and(|value| ["\"", "r\"", "r#"].iter().any(|q| value.starts_with(q)))
}

/// Whether Rust source may load a module by a `path` attribute: the word is given a string, or a macro is there that could put the two together.
pub fn may_be_in(source: &str) -> bool {
    let has_macro = source.contains("macro_rules");
    source.match_indices("path").any(|(at, word)| {
        let after = &source[at + word.len()..];
        !source[..at].ends_with(is_word)
            && !after.starts_with(is_word)
            && (has_macro || is_given_a_string(after))
    })
}

#[test]
fn every_spelling_of_a_path_attribute_is_found() {
    for source in [
        r#"#[path = "../a.inc"] mod a;"#,
        r#"#[r#path = "../a.inc"] mod a;"#,
        r##"#[path=r#"../a.inc"#] mod a;"##,
        r#"#[cfg_attr(all(), doc = "]", path = "../a.inc")] mod a;"#,
        r##"#[cfg_attr(all(), doc = "#", path = "../a.inc")] mod a;"##,
        r#"# /* */ [path = "../a.inc"] mod a;"#,
        "#[path /* a /* b */ = */ = // c\n \"../a.inc\"] mod a;",
        "#[path\u{200e}= \"../a.inc\"] mod a;",
        r#"macro_rules! m { ($p:ident) => { #[$p = "../a.inc"] mod a; } } m!(path);"#,
        r#"macro_rules! m { ($v:expr) => { #[path = $v] mod a; } } m!("../a.inc");"#,
        r#"macro_rules! m { ($($t:tt),*) => { #[$($t)*] mod a; } } m!(path, =, "../a.inc");"#,
    ] {
        assert!(may_be_in(source), "{source}");
    }
}

#[test]
fn a_light_path_in_plain_code_is_no_path_attribute() {
    for source in [
        "let path = trace(ray); if path == other {}",
        "// a path of light\nlet name = \"path\";",
        "let full_path = \"a\"; let paths = \"b\";",
        "path /* never closed",
        "path // the end",
    ] {
        assert!(!may_be_in(source), "{source}");
    }
}
