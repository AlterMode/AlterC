// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small, dependency-free pattern matcher for declarative profiles and
//! watchers. It deliberately supports only a regex subset so user data can
//! never trigger catastrophic backtracking or pull a regex engine into core:
//! literals, escaped literals, `.`, `*`, `?`, top-level `|`, `^` and `$`.

/// Maximum accepted pattern length in characters.
pub const MAX_PATTERN_CHARS: usize = 240;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Atom {
    Literal(char),
    Any,
    AnchorStart,
    AnchorEnd,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Token {
    atom: Atom,
    /// `0` = exactly once, `1` = `*`, `2` = `?`.
    quantifier: u8,
}

fn parse_sequence(pattern: &str) -> Result<Vec<Token>, String> {
    let mut tokens: Vec<Token> = Vec::new();
    let mut chars = pattern.chars().peekable();
    while let Some(ch) = chars.next() {
        let atom = match ch {
            '\\' => match chars.next() {
                Some(escaped) => Atom::Literal(escaped),
                None => return Err("pattern ends with a dangling escape".to_owned()),
            },
            '.' => Atom::Any,
            '^' => Atom::AnchorStart,
            '$' => Atom::AnchorEnd,
            other => Atom::Literal(other),
        };
        let mut quantifier = 0u8;
        if let Some(next) = chars.peek().copied() {
            if next == '*' || next == '?' {
                if matches!(atom, Atom::AnchorStart | Atom::AnchorEnd) {
                    return Err("anchors cannot be quantified".to_owned());
                }
                chars.next();
                quantifier = if next == '*' { 1 } else { 2 };
            }
        }
        tokens.push(Token { atom, quantifier });
    }
    if tokens.len() > MAX_PATTERN_CHARS {
        return Err(format!(
            "pattern is too long (max {MAX_PATTERN_CHARS} characters)"
        ));
    }
    Ok(tokens)
}

/// Split top-level alternatives on unescaped `|`. Parentheses are treated as
/// literals; callers write `\(` and `\)` for them as in the Chess profile.
fn alternatives(pattern: &str) -> Result<Vec<Vec<Token>>, String> {
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut escaped = false;
    for ch in pattern.chars() {
        if escaped {
            current.push('\\');
            current.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '|' => {
                parts.push(std::mem::take(&mut current));
            }
            other => current.push(other),
        }
    }
    if escaped {
        return Err("pattern ends with a dangling escape".to_owned());
    }
    parts.push(current);
    parts
        .into_iter()
        .map(|part| parse_sequence(&part))
        .collect()
}

fn match_tokens(tokens: &[Token], text: &[char], start: usize) -> bool {
    // (token index, text index) states already explored; keeps `*` linear-ish.
    let mut seen = std::collections::HashSet::new();
    let mut stack: Vec<(usize, usize)> = vec![(0, start)];
    while let Some((ti, xi)) = stack.pop() {
        if !seen.insert((ti, xi)) {
            continue;
        }
        if ti == tokens.len() {
            return true;
        }
        let token = &tokens[ti];
        match &token.atom {
            Atom::AnchorStart => {
                if xi == 0 {
                    stack.push((ti + 1, xi));
                }
            }
            Atom::AnchorEnd => {
                if xi == text.len() {
                    stack.push((ti + 1, xi));
                }
            }
            atom => {
                let matches_at = |pos: usize| match atom {
                    Atom::Literal(ch) => text.get(pos).copied() == Some(*ch),
                    Atom::Any => pos < text.len(),
                    _ => false,
                };
                match token.quantifier {
                    0 => {
                        if matches_at(xi) {
                            stack.push((ti + 1, xi + 1));
                        }
                    }
                    2 => {
                        stack.push((ti + 1, xi));
                        if matches_at(xi) {
                            stack.push((ti + 1, xi + 1));
                        }
                    }
                    _ => {
                        // Greedy/unlimited repetition: try consuming one more,
                        // and also try moving past the token at the current pos.
                        stack.push((ti + 1, xi));
                        if matches_at(xi) {
                            stack.push((ti, xi + 1));
                        }
                    }
                }
            }
        }
    }
    false
}

fn match_alternative(tokens: &[Token], text: &[char]) -> bool {
    let anchored_start = matches!(tokens.first().map(|t| &t.atom), Some(Atom::AnchorStart));
    let anchored_end = matches!(tokens.last().map(|t| &t.atom), Some(Atom::AnchorEnd));
    if anchored_start && anchored_end {
        return match_tokens(tokens, text, 0);
    }
    if anchored_start {
        return match_tokens(tokens, text, 0);
    }
    if anchored_end {
        // Try each suffix; `$` only succeeds at end of text.
        return (0..=text.len()).any(|start| match_tokens(tokens, text, start));
    }
    (0..=text.len()).any(|start| match_tokens(tokens, text, start))
}

/// Match `pattern` against `text` using the documented subset.
pub fn regex_lite_matches(pattern: &str, text: &str) -> Result<bool, String> {
    if pattern.chars().count() > MAX_PATTERN_CHARS {
        return Err(format!(
            "pattern is too long (max {MAX_PATTERN_CHARS} characters)"
        ));
    }
    if pattern.is_empty() {
        return Ok(text.is_empty());
    }
    let text_chars: Vec<char> = text.chars().collect();
    let alts = alternatives(pattern)?;
    Ok(alts
        .iter()
        .any(|tokens| match_alternative(tokens, &text_chars)))
}

/// Convenience wrapper for stored patterns: invalid patterns never match.
pub fn regex_lite_matches_lenient(pattern: &str, text: &str) -> bool {
    regex_lite_matches(pattern, text).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_chess_turn_patterns_and_alternatives() {
        let white = r"\(White to Move\)";
        let black = r"\(Black to Move\)|Thinking";
        assert!(
            regex_lite_matches(white, "Game 1 | Bahmani - Computer   (White to Move)").unwrap()
        );
        assert!(
            !regex_lite_matches(white, "Game 1 | Bahmani - Computer   (Black to Move)").unwrap()
        );
        assert!(
            regex_lite_matches(black, "Game 1 | Bahmani - Computer   (Black to Move)").unwrap()
        );
        assert!(regex_lite_matches(black, "Chess — Computer Thinking").unwrap());
        assert!(
            !regex_lite_matches(black, "Game 1 | Bahmani - Computer   (White to Move)").unwrap()
        );
    }

    #[test]
    fn supports_anchors_dot_star_and_question() {
        assert!(regex_lite_matches("^Notes.*", "Notes — Draft").unwrap());
        assert!(!regex_lite_matches("^Notes$", "Notes — Draft").unwrap());
        assert!(regex_lite_matches("^No.es$", "Notes").unwrap());
        assert!(regex_lite_matches("colou?r", "color").unwrap());
        assert!(regex_lite_matches("colou?r", "colour").unwrap());
        assert!(regex_lite_matches(r"literal\*star", "literal*star").unwrap());
        assert!(!regex_lite_matches(r"literal\*star", "literalstar").unwrap());
    }

    #[test]
    fn rejects_overlong_and_dangling_patterns() {
        let long = "a".repeat(MAX_PATTERN_CHARS + 1);
        assert!(regex_lite_matches(&long, "a").is_err());
        assert!(regex_lite_matches("abc\\", "abc").is_err());
    }
}
