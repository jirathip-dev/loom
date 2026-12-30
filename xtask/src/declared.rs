use crate::token::{tokens, with_operators};

pub const UNSHIPPED: [&str; 4] = [
    "cfg(kani)",
    "cfg(test)",
    "cfg(any(kani,test))",
    "cfg(any(test,kani))",
];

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
            let (rest, group) = before.split_at(at);
            return match group {
                [_, inside @ .., _] => Some((rest, inside)),
                _ => None,
            };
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
        let mut pairs = attribute.windows(2);
        pairs.any(|two| matches!(two, [word, "="] if is_path(word)))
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
                [outer @ .., "mod", name] => Scope::Module(declared(outer, name, "{", &scopes)),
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
            return function.get(start..=at).unwrap_or_default();
        }
    }
    &[]
}

pub(crate) fn times_in_function(source: &str, name: &str, code: &str) -> Option<usize> {
    let (tokens, code) = (with_operators(source), with_operators(code));
    let from = (0..tokens.len()).map(|at| tokens.split_at(at).1);
    let named = from.filter(|from| from.starts_with(&["fn", name]));
    let mut times = named.map(|function| {
        let body = body(function);
        body.windows(code.len().max(1))
            .filter(|it| *it == code)
            .count()
    });
    times.next().map(|first| first + times.sum::<usize>())
}

/// A function with a body.
#[derive(Debug)]
pub struct Function<'a> {
    pub name: &'a str,
    pub ships: bool,
    pub is_proof: bool,
    pub is_property: bool,
}

fn without_qualifiers<'a, 'b>(mut before: &'a [&'b str]) -> &'a [&'b str] {
    while let [rest @ .., "const" | "async" | "unsafe" | "extern"] | [rest @ .., "extern", _] =
        before
    {
        before = rest;
    }
    before
}

/// Every function of the source that has a body: whether a build that ships has it, whether Kani proves it, and whether it stands in a `proptest!`.
pub fn functions(source: &str) -> Vec<Function<'_>> {
    let tokens = tokens(source);
    let (mut found, mut scopes) = (Vec::new(), Vec::new());
    for at in 0..tokens.len() {
        let (before, rest) = tokens.split_at(at);
        match rest {
            ["fn", name, ..] if *name != "(" && !body(rest).is_empty() => {
                let attributes = attributes(without_qualifiers(before));
                let all = attributes.iter().map(|it| it.concat()).collect::<Vec<_>>();
                let is_proof = all.iter().any(|it| it == "kani::proof");
                let is_test = all.iter().any(|it| it == "test");
                let in_module =
                    |scope: &(Scope, bool)| matches!(&scope.0, Scope::Module(one) if !one.ships);
                found.push(Function {
                    name,
                    ships: !is_proof
                        && !is_test
                        && !is_unshipped(&attributes)
                        && !scopes.iter().any(in_module),
                    is_proof,
                    is_property: is_test && scopes.iter().any(|(_, is_property)| *is_property),
                });
            }
            ["{" | "(" | "[", ..] => scopes.push(match before {
                [outer @ .., "mod", name] => {
                    (Scope::Module(declared(outer, name, "{", &[])), false)
                }
                [.., "proptest", "!"] => (Scope::Macro, true),
                _ => (scope(before), false),
            }),
            ["}" | ")" | "]", ..] => {
                scopes.pop();
            }
            _ => {}
        }
    }
    found
}
