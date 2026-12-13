use regex::Regex;
use std::sync::LazyLock;

// Resolve only explicit, terminal corrections. Keep the modifier ("this",
// "next", etc.) outside the match. Never guess a speaker's intended date.
fn correct_date(input: &str) -> Option<String> {
    static DATE: LazyLock<Regex> = LazyLock::new(|| {
        const DAY: &str = "monday|tuesday|wednesday|thursday|friday|saturday|sunday";
        Regex::new(&format!(
            r"(?ix)\b(?P<old>weekend|{DAY})[.,]?\s+
            (?:i\s+mean|sorry,?\s+i\s+mean|actually),?\s+
            (?P<day>{DAY})(?P<time>\s+(?:morning|afternoon|evening|night))?
            (?P<end>[.!?]?)$"
        ))
        .unwrap()
    });
    let text = input.trim();
    if let Some(c) = DATE.captures(text) {
        let prefix = &text[..c.get(0)?.start()];
        if words(prefix).iter().any(|w| {
            matches!(w.as_str(), "not" | "never" | "no" | "except" | "cannot") || w.ends_with("n't")
        }) {
            return None;
        }
        let day = c["day"].to_ascii_lowercase();
        if c["old"].eq_ignore_ascii_case("weekend")
            && (!(day == "saturday" || day == "sunday")
                || !prefix.to_ascii_lowercase().ends_with("this "))
        {
            return None;
        }
        let time = c.name("time").map_or("", |m| m.as_str());
        let mut result = format!("{prefix}{}{time}{}", capitalize(&day), &c["end"]);
        if c["end"].is_empty() {
            result.push('.');
        }
        return Some(capitalize(&result));
    }
    None
}

fn format_list(text: &str) -> Option<String> {
    static LIST: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)^((?:my |the )?(?:shopping|grocery|packing|to-do) list(?: is)?):? +",
            r"([a-z -]+(?:, +[a-z -]+){2,})\.?$"
        ))
        .unwrap()
    });
    let captures = LIST.captures(text)?;
    let mut items: Vec<_> = captures[2].split(", ").map(str::trim).collect();
    let last = items.last_mut()?;
    if last.to_ascii_lowercase().starts_with("and ") {
        *last = last[4..].trim();
    }
    if items.iter().any(|item| {
        let mut tokens = item.split_whitespace();
        item.is_empty()
            || tokens.clone().count() > 4
            || tokens.any(|w| {
                matches!(
                    w.to_ascii_lowercase().as_str(),
                    "and" | "or" | "but" | "not" | "except" | "no" | "then"
                )
            })
    }) {
        return None;
    }
    let mut result = format!("{}:", capitalize(&captures[1]));
    for item in items {
        result.push_str(&format!("\n- {}", capitalize(item)));
    }
    Some(result)
}

// Limit restarts to common phrases. Never deduplicate arbitrary words or numbers.
pub(super) fn quick_edit(input: &str) -> Option<String> {
    if input.len() > 32000 || input.contains(['\n', '\r', '@', '/', '\\', '_', '"', '\x60']) {
        return None;
    }
    static RESTARTS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        [
            "I wanted to",
            "I want to",
            "I would like to",
            "can you",
            "could you",
            "we need to",
            "the",
        ]
        .iter()
        .map(|phrase| Regex::new(&format!(r"(?i)\b({phrase})(?: +{phrase})+\b")).unwrap())
        .collect()
    });
    let mut text = input.trim().to_owned();
    for pattern in RESTARTS.iter() {
        text = pattern
            .replace_all(&text, |c: &regex::Captures| {
                if c[1].eq_ignore_ascii_case("the") && c[0].contains(" The") {
                    c[0].to_owned()
                } else {
                    c[1].to_owned()
                }
            })
            .into_owned();
    }
    if let Some(corrected) = correct_date(&text) {
        text = corrected;
    }
    if let Some(list) = format_list(&text) {
        text = list;
    }
    (text != input.trim() && protected(input) == protected(&text)).then_some(text)
}

// Bound generation to short plain text. Skip the slow model when a rule
// already produced a punctuated sentence or formatted a list.
pub(super) fn should_enhance(input: &str, smart: &str) -> bool {
    !smart.trim().is_empty()
        && smart.len() <= 900
        && !smart.contains("[[END]]")
        && !smart.contains("<|")
        && !smart.contains(['\n', '\r'])
        && !(input != smart && smart.ends_with(['.', '!', '?']))
}

// Preserve whole tokens, including leading decimals, signs, currency, addresses,
// domain names and identifiers. Ignore only trailing sentence punctuation.
fn protected(text: &str) -> Vec<&str> {
    text.split_whitespace()
        .map(|s| s.trim_end_matches([',', '.', '!', '?', ';', ':']))
        .filter(|s| {
            s.chars().any(|c| {
                c.is_numeric()
                    || "@./\\_:+%$#=&<>|~^*{}[]\x60".contains(c)
                    || matches!(c, '\u{20ac}' | '\u{a3}' | '\u{2212}' | '\u{a5}')
            }) || (s.contains('-') && *s != "-")
        })
        .collect()
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

// Compare in order, including repetitions. Set overlap allowed a changed
// recipient or a dropped negation in sufficiently long transcripts.
fn words(text: &str) -> Vec<String> {
    text.replace('\u{2019}', "'")
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .map(|s| s.trim_matches('\'').to_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

pub(super) fn validate_cleanup(input: &str, output: &str) -> Result<String, String> {
    let (text, tail) = output
        .split_once("[[END]]")
        .ok_or("Cleanup output was incomplete")?;
    if !matches!(tail.trim(), "" | "[end of text]") {
        return Err("Unexpected text after cleanup".into());
    }
    let text = text.trim();
    if text.is_empty() || text.len() > input.len() * 2 + 40 || input.contains("[[END]]") {
        return Err("Cleanup changed too much text".into());
    }
    if protected(input) != protected(text) {
        return Err("Cleanup changed a number or identifier".into());
    }
    let before = words(input);
    let after = words(text);
    // Only deterministic list formatting may remove the last "and".
    if text.contains("\n- ") {
        if format_list(input).as_deref() == Some(text) {
            return Ok(text.to_owned());
        }
        return Err("Unexpected list conversion".into());
    }
    if before.is_empty() || before != after {
        return Err("Cleanup changed the dictated words".into());
    }
    Ok(text.to_owned())
}
