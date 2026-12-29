use crate::path_attribute::{is_word, next_token};

pub const UNSHIPPED: [&str; 4] = [
    "cfg(kani)",
    "cfg(test)",
    "cfg(any(kani,test))",
    "cfg(any(test,kani))",
];

fn quoted(text: &str, quote: char) -> usize {
    let mut chars = text.char_indices().skip(1);
    while let Some((at, c)) = chars.next() {
        if c == '\\' {
            chars.next();
        } else if c == quote {
            return at + 1;
        }
    }
    text.len()
}

fn raw(text: &str, prefix: usize) -> Option<usize> {
    let after = &text[prefix..];
    let inside = after.trim_start_matches('#').strip_prefix('"')?;
    let hashes = &after[..after.len() - inside.len() - 1];
    let end = format!("\"{hashes}");
    let open = text.len() - inside.len();
    Some(
        inside
            .find(&end)
            .map_or(text.len(), |at| open + at + end.len()),
    )
}

fn token_length(text: &str) -> usize {
    let word = text.find(|c| !is_word(c)).unwrap_or(text.len());
    if ["r", "br", "cr"].contains(&&text[..word])
        && let Some(length) = raw(text, word)
    {
        return length;
    }
    if let Some(name) = text.strip_prefix("r#") {
        return 2 + name.find(|c| !is_word(c)).unwrap_or(name.len());
    }
    let mut chars = text.chars();
    match (chars.next(), chars.next(), chars.next()) {
        _ if word > 0 => word,
        (Some('"'), ..) => quoted(text, '"'),
        (Some('\''), Some('\\'), _) | (Some('\''), _, Some('\'')) => quoted(text, '\''),
        (first, ..) => first.map_or(0, char::len_utf8),
    }
}

/// The tokens of Rust source, with no comment among them; a string or a character is one.
pub fn tokens(source: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = next_token(source);
    while !rest.is_empty() {
        let (token, after) = rest.split_at(token_length(rest));
        found.push(token);
        rest = next_token(after);
    }
    found
}

fn last_group<'a, 'b>(
    before: &'a [&'b str],
    open: &str,
    close: &str,
) -> Option<(&'a [&'b str], &'a [&'b str])> {
    let mut depth = 0;
    for (at, token) in before.iter().enumerate().rev() {
        if *token == close {
            depth += 1;
        } else if *token == open {
            depth -= 1;
        }
        if depth == 0 {
            return (at + 1 < before.len())
                .then(|| (&before[..at], &before[at + 1..before.len() - 1]));
        }
    }
    None
}

fn without_visibility<'a, 'b>(before: &'a [&'b str]) -> &'a [&'b str] {
    let outside = last_group(before, "(", ")").map_or(before, |(rest, _)| rest);
    outside.strip_suffix(&["pub"]).unwrap_or(before)
}

fn attributes<'a, 'b>(before: &'a [&'b str]) -> Vec<&'a [&'b str]> {
    let mut before = without_visibility(before);
    let mut found = Vec::new();
    while let Some((rest, attribute)) = last_group(before, "[", "]")
        && let Some(rest) = rest.strip_suffix(&["#"])
    {
        found.push(attribute);
        before = rest;
    }
    found
}

fn is_unshipped(attributes: &[&[&str]]) -> bool {
    let mut all = attributes.iter();
    all.any(|attribute| UNSHIPPED.contains(&&*attribute.concat()))
}

fn plain_string(token: &str) -> Option<&str> {
    let raw = token.strip_prefix('r');
    let quoted = raw.unwrap_or(token).trim_matches('#');
    let inside = quoted.strip_prefix('"')?.strip_suffix('"')?;
    (raw.is_some() || !inside.contains('\\')).then_some(inside)
}

/// How a module says where its file is; `cargo-mutants` does not follow a `path` in a `cfg_attr` or what a macro declares.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    ByName,
    ByPath(String),
    Unfollowed,
}

fn place(attributes: &[&[&str]]) -> Place {
    let is_path = |word: &&str| ["path", "r#path"].contains(word);
    let has_path = |attribute: &&&[&str]| {
        attribute
            .windows(2)
            .any(|two| is_path(&two[0]) && two[1] == "=")
    };
    let paths: Vec<_> = attributes.iter().filter(has_path).collect();
    match paths[..] {
        [] => Place::ByName,
        [[word, "=", path]] if is_path(word) => {
            plain_string(path).map_or(Place::Unfollowed, |path| Place::ByPath(path.to_owned()))
        }
        _ => Place::Unfollowed,
    }
}

/// A module that Rust source declares, or a file it takes in by `include!`.
#[derive(Debug)]
pub struct Declared {
    pub name: String,
    pub has_own_file: bool,
    pub ships: bool,
    pub place: Place,
    /// The inline modules it is in, outermost first.
    pub within: Vec<String>,
}

enum Scope {
    Module(Declared),
    Macro,
    Other,
}

fn scope(before: &[&str]) -> Scope {
    match before {
        [.., "!"] | [.., "macro_rules", "!", _] => Scope::Macro,
        _ => Scope::Other,
    }
}

fn declared(before: &[&str], name: &str, end: &str, scopes: &[Scope]) -> Declared {
    let attributes = attributes(before);
    let mut one = Declared {
        name: name.trim_start_matches("r#").to_owned(),
        has_own_file: end != "{",
        ships: !is_unshipped(&attributes),
        place: place(&attributes),
        within: Vec::new(),
    };
    for scope in scopes {
        match scope {
            Scope::Module(outer) => {
                one.ships &= outer.ships;
                one.within.push(outer.name.clone());
                if outer.place != Place::ByName {
                    one.place = Place::Unfollowed;
                }
            }
            Scope::Macro => one.place = Place::Unfollowed,
            Scope::Other => {}
        }
    }
    if end == "!" {
        one.place = Place::Unfollowed;
    }
    one
}

/// Every module the source declares, inline ones too, and every `include!`.
pub fn declarations(source: &str) -> Vec<Declared> {
    let tokens = tokens(source);
    let (mut found, mut scopes) = (Vec::new(), Vec::new());
    for at in 0..tokens.len() {
        let (before, rest) = tokens.split_at(at);
        match rest {
            ["mod", name, end @ (";" | "{"), ..]
            | ["mod", "$", name, end @ ";", ..]
            | [name @ "include", end @ "!", "(" | "[" | "{", ..] => {
                found.push(declared(before, name, end, &scopes));
            }
            ["{" | "(" | "[", ..] => scopes.push(match before {
                [.., "mod", name] => Scope::Module(declared(&before[..at - 2], name, "{", &scopes)),
                _ => scope(before),
            }),
            ["}" | ")" | "]", ..] => {
                scopes.pop();
            }
            _ => {}
        }
    }
    found
}

/// Whether the source holds the module `name` inline, and never for a build that ships.
pub fn inline_is_unshipped(source: &str, name: &str) -> bool {
    let mut all = declarations(source);
    all.retain(|one| one.name == name && !one.has_own_file);
    !all.is_empty() && all.iter().all(|one| !one.ships)
}

const OPERATORS: [&str; 22] = [
    "<<=", ">>=", "&&", "||", "==", "!=", "<=", ">=", "->", "=>", "+=", "-=", "*=", "/=", "%=",
    "&=", "|=", "^=", "<<", ">>", "..", "::",
];

fn with_operators(source: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = next_token(source);
    while !rest.is_empty() {
        let operator = OPERATORS.iter().find(|it| rest.starts_with(**it));
        let (token, after) =
            rest.split_at(operator.map_or_else(|| token_length(rest), |it| it.len()));
        found.push(token);
        rest = next_token(after);
    }
    found
}

fn body<'a, 'b>(function: &'a [&'b str]) -> &'a [&'b str] {
    let (mut depth, mut start) = (0, None);
    for (at, token) in function.iter().enumerate() {
        match *token {
            ";" if depth == 0 => return &[],
            "{" if depth == 0 => {
                start = Some(at);
                depth = 1;
            }
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            _ => {}
        }
        if let Some(start) = start.filter(|_| depth == 0) {
            return &function[start..=at];
        }
    }
    &[]
}

/// How often `code` is in the bodies of the functions of that name, if the source has one.
pub fn times_in_function(source: &str, name: &str, code: &str) -> Option<usize> {
    let (tokens, code) = (with_operators(source), with_operators(code));
    let named = |at: &usize| tokens[*at..].starts_with(&["fn", name]);
    let mut times = (0..tokens.len()).filter(named).map(|at| {
        let body = body(&tokens[at..]);
        body.windows(code.len().max(1))
            .filter(|it| *it == code)
            .count()
    });
    times.next().map(|first| first + times.sum::<usize>())
}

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
            "#[path = r#\"b.rs\"#] #[cfg(unix)] mod r#a;",
            by_path("b.rs"),
            &[],
        ),
        ("mod b { fn c() {} mod d { mod a; } }", ByName, &["b", "d"]),
        (
            "mod b { #[path = \"c.rs\"] mod a; }",
            by_path("c.rs"),
            &["b"],
        ),
        ("mod b { mod c {} } mod d; mod a;", ByName, &[]),
        ("fn b() { !(1 == 2) } mod a;", ByName, &[]),
        ("m!(b); mod a;", ByName, &[]),
        ("#[path = \"c\"] mod b { mod a; }", Unfollowed, &["b"]),
        ("#[path = \"\\u{62}.rs\"] mod a;", Unfollowed, &[]),
        ("#[path = concat!(\"b\", \".rs\")] mod a;", Unfollowed, &[]),
        (
            "#[path = \"b.rs\"] #[path = \"c.rs\"] mod a;",
            Unfollowed,
            &[],
        ),
        ("#[cfg_attr(unix, path = \"b.rs\")] mod a;", Unfollowed, &[]),
        (
            "#[cfg_attr(unix, r#path = \"b.rs\")] mod a;",
            Unfollowed,
            &[],
        ),
        ("m! { mod a; }", Unfollowed, &[]),
        ("m!(b, { mod a; });", Unfollowed, &[]),
        ("macro_rules! m { () => { mod a; } }", Unfollowed, &[]),
        (
            "macro_rules! m { ($a:ident) => { mod $a; } }",
            Unfollowed,
            &[],
        ),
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
