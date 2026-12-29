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
    let (_, after) = text.split_at(prefix);
    let inside = after.trim_start_matches('#').strip_prefix('"')?;
    let (hashes, _) = after.split_at(after.len() - inside.len() - 1);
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
    if ["r", "br", "cr"].contains(&text.split_at(word).0)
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

const OPERATORS: [&str; 22] = [
    "<<=", ">>=", "&&", "||", "==", "!=", "<=", ">=", "->", "=>", "+=", "-=", "*=", "/=", "%=",
    "&=", "|=", "^=", "<<", ">>", "..", "::",
];

pub(crate) fn with_operators(source: &str) -> Vec<&str> {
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
