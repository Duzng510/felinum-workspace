//! SPDX expression evaluation against the dependency licence allowlist.

pub const LICENCE_ALLOWLIST: &[&str] = &[
    "MIT",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "ISC",
    "Unicode-3.0",
    "Zlib",
    "CC0-1.0",
    "Unlicense",
];

fn is_allowed(id: &str) -> bool {
    LICENCE_ALLOWLIST.contains(&id)
}

fn tokenize(expression: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    for chunk in expression.split_whitespace() {
        let mut current = String::new();
        for ch in chunk.chars() {
            if ch == '(' || ch == ')' {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
                tokens.push(ch.to_string());
            } else {
                current.push(ch);
            }
        }
        if !current.is_empty() {
            tokens.push(current);
        }
    }
    tokens
}

fn parse_or(tokens: &[String], cursor: &mut usize) -> Option<bool> {
    let mut value = parse_and(tokens, cursor)?;
    while tokens.get(*cursor).is_some_and(|token| token == "OR") {
        *cursor += 1;
        value = parse_and(tokens, cursor)? || value;
    }
    Some(value)
}

fn parse_and(tokens: &[String], cursor: &mut usize) -> Option<bool> {
    let mut value = parse_atom(tokens, cursor)?;
    while tokens.get(*cursor).is_some_and(|token| token == "AND") {
        *cursor += 1;
        value = parse_atom(tokens, cursor)? && value;
    }
    Some(value)
}

fn parse_atom(tokens: &[String], cursor: &mut usize) -> Option<bool> {
    let token = tokens.get(*cursor)?;
    if token == "(" {
        *cursor += 1;
        let value = parse_or(tokens, cursor)?;
        if tokens.get(*cursor)? != ")" {
            return None;
        }
        *cursor += 1;
        return Some(value);
    }
    if token == ")" || token == "OR" || token == "AND" {
        return None;
    }
    *cursor += 1;
    Some(is_allowed(token))
}

pub fn evaluate(expression: &str) -> bool {
    let tokens = tokenize(expression);
    if tokens.is_empty() {
        return false;
    }
    let mut cursor = 0usize;
    parse_or(&tokens, &mut cursor).is_some_and(|value| cursor == tokens.len() && value)
}

#[cfg(test)]
mod tests {
    use super::evaluate;

    #[test]
    fn allowlisted_id_passes() {
        assert!(evaluate("MIT"));
        assert!(evaluate("Apache-2.0"));
        assert!(evaluate("Unicode-3.0"));
    }

    #[test]
    fn copyleft_survives_only_through_an_or_branch() {
        assert!(evaluate("MIT OR GPL-3.0-only"));
        assert!(evaluate("GPL-3.0-only OR Apache-2.0"));
        assert!(!evaluate("GPL-3.0-only"));
        assert!(!evaluate("GPL-3.0-only AND MIT"));
        assert!(evaluate("(MIT OR Apache-2.0) AND ISC"));
        assert!(!evaluate("(MIT AND GPL-3.0-only) OR LGPL-2.1-only"));
    }

    #[test]
    fn identifier_outside_the_allowlist_fails() {
        assert!(!evaluate("BSD"));
        assert!(!evaluate("mit"));
        assert!(!evaluate("MPL-2.0"));
    }

    #[test]
    fn malformed_expression_fails() {
        assert!(!evaluate(""));
        assert!(!evaluate("MIT OR"));
        assert!(!evaluate("(MIT"));
        assert!(!evaluate("MIT Apache-2.0"));
    }
}
