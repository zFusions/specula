//! Text utilities: feed content is untrusted — everything rendered to Discord or
//! the UI goes through these functions. Output is always plain text, never HTML.

const CONTROL_REPLACEMENT: char = '\u{FFFD}';

/// Strip HTML tags, decode the most common entities, remove control characters
/// (except \n and \t) and collapse whitespace. Does not attempt full HTML
/// parsing — feed summaries are short excerpts.
pub fn clean_text(input: &str) -> String {
    let without_tags = strip_tags(input);
    let decoded = decode_entities(&without_tags);
    let mut out = String::with_capacity(decoded.len());
    for ch in decoded.chars() {
        if ch == '\n' || ch == '\t' {
            out.push(ch);
        } else if ch.is_control() {
            out.push(CONTROL_REPLACEMENT);
        } else {
            out.push(ch);
        }
    }
    collapse_whitespace(&out).trim().to_string()
}

fn strip_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn decode_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];
        if let Some(semi) = after.find(';') {
            if semi <= 10 {
                let entity = &after[1..semi];
                if let Some(decoded) = named_entity(entity) {
                    out.push_str(decoded);
                    rest = &after[semi + 1..];
                    continue;
                }
                if let Some(num) = entity
                    .strip_prefix("#x")
                    .or_else(|| entity.strip_prefix("#X"))
                {
                    if let Ok(n) = u32::from_str_radix(num, 16) {
                        if let Some(c) = char::from_u32(n) {
                            out.push(c);
                            rest = &after[semi + 1..];
                            continue;
                        }
                    }
                } else if let Some(num) = entity.strip_prefix('#') {
                    if let Ok(n) = num.parse::<u32>() {
                        if let Some(c) = char::from_u32(n) {
                            out.push(c);
                            rest = &after[semi + 1..];
                            continue;
                        }
                    }
                }
            }
        }
        out.push('&');
        rest = &after[1..];
    }
    out.push_str(rest);
    out
}

fn named_entity(e: &str) -> Option<&'static str> {
    Some(match e {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" | "#39" => "'",
        "nbsp" => " ",
        "mdash" => "—",
        "ndash" => "–",
        "hellip" => "…",
        "lsquo" | "rsquo" => "'",
        "ldquo" | "rdquo" => "\"",
        "laquo" => "«",
        "raquo" => "»",
        _ => return None,
    })
}

fn collapse_whitespace(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last_ws = true; // trim leading
    for ch in input.chars() {
        if ch.is_whitespace() {
            if !last_ws {
                out.push(' ');
            }
            last_ws = true;
        } else {
            out.push(ch);
            last_ws = false;
        }
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Normalize a title for dedup/similarity: lowercase, keep alphanumeric tokens
/// (unicode-aware), single spaces.
pub fn normalize_title(title: &str) -> String {
    let cleaned = clean_text(title).to_lowercase();
    let mut out = String::with_capacity(cleaned.len());
    let mut pending_space = false;
    for ch in cleaned.chars() {
        if ch.is_alphanumeric() {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            out.push(ch);
        } else {
            pending_space = true;
        }
    }
    out
}

/// Whole-phrase match on normalized text: `needle` must sit on token
/// boundaries so "ai" doesn't match "said" or "airtag", "api" doesn't
/// match "rapid". Both inputs must already be normalized (lowercase,
/// single spaces, alphanumeric tokens).
pub fn contains_phrase(haystack: &str, needle: &str) -> bool {
    !needle.is_empty() && format!(" {haystack} ").contains(&format!(" {needle} "))
}

/// Split prose into sentences, keeping the end punctuation. A `.`, `!` or `?`
/// only ends a sentence when followed by whitespace, so "GPT-6.3", "v1.34" or
/// "example.com" stay whole.
pub fn split_sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        current.push(ch);
        if matches!(ch, '.' | '!' | '?' | '…')
            && chars.peek().is_none_or(|next| next.is_whitespace())
            && !(ch == '.' && ends_with_abbreviation(&current))
        {
            let s = current.trim();
            if !s.is_empty() {
                out.push(s.to_string());
            }
            current.clear();
        }
    }
    let s = current.trim();
    if !s.is_empty() {
        out.push(s.to_string());
    }
    out
}

/// "confirmed Dec." / "U.S." / "Acme Inc." / "J. Smith": a period that does
/// not end the sentence.
fn ends_with_abbreviation(current: &str) -> bool {
    let word = current
        .trim_end_matches('.')
        .rsplit(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or("");
    if word.is_empty() {
        return false;
    }
    // Initials and dotted acronyms: "J.", "U.S", "e.g".
    if word.chars().count() == 1 && word.chars().all(char::is_uppercase) {
        return true;
    }
    if word.contains('.') && word.split('.').all(|p| p.chars().count() <= 2) {
        return true;
    }
    const ABBREV: &[&str] = &[
        "jan", "feb", "mar", "apr", "jun", "jul", "aug", "sep", "sept", "oct", "nov", "dec", "mr",
        "mrs", "ms", "dr", "prof", "inc", "corp", "ltd", "co", "no", "vs", "st", "jr", "sr",
        "approx", "dept", "gov", "gen", "sen", "rep", "fig", "mt",
    ];
    ABBREV.contains(&word.to_lowercase().as_str())
}

/// Truncate to `max_chars` on a char boundary, appending `suffix` if cut.
pub fn truncate_chars(input: &str, max_chars: usize, suffix: &str) -> String {
    if input.chars().count() <= max_chars {
        return input.to_string();
    }
    let keep = max_chars.saturating_sub(suffix.chars().count());
    let mut out: String = input.chars().take(keep).collect();
    out.push_str(suffix);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abbreviations_do_not_end_sentences() {
        let s = split_sentences(
            "The district confirmed Dec. 18 that data was stolen. The U.S. agency said Acme Inc. was hit. Next one!",
        );
        assert_eq!(s.len(), 3, "{s:?}");
        assert!(s[0].ends_with("stolen."));
        assert!(s[1].contains("Acme Inc. was hit."));
    }

    #[test]
    fn strips_tags_and_entities() {
        assert_eq!(
            clean_text("<p>Hello &amp; <b>world</b> &#8212; test</p>"),
            "Hello & world — test"
        );
    }

    #[test]
    fn removes_control_chars() {
        assert_eq!(clean_text("a\u{0007}b\nc"), "a\u{FFFD}b c");
    }

    #[test]
    fn normalizes_titles() {
        assert_eq!(
            normalize_title("CVE-2026-1234: RCE in Foo!"),
            "cve 2026 1234 rce in foo"
        );
    }

    #[test]
    fn sentences_keep_version_numbers() {
        assert_eq!(
            split_sentences("OpenAI ships GPT-6.3 Astra today. It runs on v1.34! Done"),
            vec![
                "OpenAI ships GPT-6.3 Astra today.",
                "It runs on v1.34!",
                "Done"
            ]
        );
    }

    #[test]
    fn truncates_on_char_boundary() {
        assert_eq!(truncate_chars("abcdef", 4, "…"), "abc…");
        assert_eq!(truncate_chars("ab", 4, "…"), "ab");
    }
}
