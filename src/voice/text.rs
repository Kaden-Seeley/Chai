const FILLERS: [&str; 16] =
    ["um", "umm", "ummm", "uh", "uhh", "uhhh", "uhm", "uhmm", "erm", "er", "err", "ah", "ahh", "hmm", "hm", "mm"];

const HALLUCINATIONS: [&str; 6] = ["thank you.", "thanks for watching!", "thanks for watching.", "you", "you.", "bye."];

fn is_filler(word: &str) -> bool {
    let w: String = word.chars().filter(|c| c.is_alphabetic()).collect::<String>().to_lowercase();
    !w.is_empty() && FILLERS.contains(&w.as_str())
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut close: Option<char> = None;
    for c in s.chars() {
        match close {
            Some(end) if c == end => close = None,
            Some(_) => {}
            None => match c {
                '[' => close = Some(']'),
                '(' => close = Some(')'),
                '*' => close = Some('*'),
                _ => out.push(c),
            },
        }
    }
    out
}

pub fn clean(raw: &str) -> String {
    let text = strip_tags(raw);
    if HALLUCINATIONS.contains(&text.trim().to_lowercase().as_str()) {
        return String::new();
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut out: Vec<String> = Vec::with_capacity(words.len());
    let mut capitalize_next = false;
    for word in words {
        if is_filler(word) {
            let end: String = word.chars().rev().take_while(|c| matches!(c, '.' | '!' | '?')).collect();
            if let Some(prev) = out.last_mut() {
                if word.ends_with(',') && prev.ends_with(',') {
                    prev.pop();
                }
                if !end.is_empty() {
                    let trimmed = prev.trim_end_matches([',', ';']).to_string();
                    *prev = trimmed + &end.chars().rev().collect::<String>();
                }
            } else {
                capitalize_next = true;
            }
            if out.last().is_some_and(|p| p.ends_with(['.', '!', '?'])) {
                capitalize_next = true;
            }
            continue;
        }
        let mut w = word.to_string();
        if capitalize_next {
            w = capitalize(&w);
            capitalize_next = false;
        }
        out.push(w);
    }
    let mut s = out.join(" ");
    while s.contains(", ,") {
        s = s.replace(", ,", ",");
    }
    s = s.replace(" ,", ",").replace(",.", ".").replace(",?", "?").replace(",!", "!");
    let s = s.trim().trim_start_matches([',', ';']).trim();
    let s = s.strip_suffix(',').unwrap_or(s);
    capitalize(s)
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(first) => first.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn removes_fillers_and_fixes_punctuation() {
        assert_eq!(clean(" Um, so I think, uh, we should go."), "So I think we should go.");
        assert_eq!(clean("Uh hello there."), "Hello there.");
        assert_eq!(clean("I was, um, going to say."), "I was going to say.");
        assert_eq!(clean("That's it, um."), "That's it.");
        assert_eq!(clean("Okay. Um, next thing."), "Okay. Next thing.");
        assert_eq!(clean("hmm, let me check"), "Let me check");
    }

    #[test]
    fn keeps_real_words() {
        assert_eq!(clean("Erma said the error was uhuru."), "Erma said the error was uhuru.");
        assert_eq!(clean("I'm here."), "I'm here.");
    }

    #[test]
    fn drops_sound_tags_and_silence_lines() {
        assert_eq!(clean("[BLANK_AUDIO]"), "");
        assert_eq!(clean(" Thank you."), "");
        assert_eq!(clean("(coughs) Send the email."), "Send the email.");
    }
}
