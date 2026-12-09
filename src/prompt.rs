pub fn requests_retry(instruction: &str) -> bool {
    let text = instruction.to_ascii_lowercase();
    let words: Vec<_> = text
        .split(|c: char| !c.is_alphabetic() && c != '\'')
        .filter(|word| !word.is_empty())
        .collect();
    words.iter().enumerate().any(|(i, &word)| {
        let retry = word == "retry" || (word == "try" && words.get(i + 1) == Some(&"again"));
        retry
            && !words[i.saturating_sub(2)..i]
                .iter()
                .any(|w| matches!(*w, "not" | "don't" | "never"))
    })
}

pub fn instructions(prompt: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    for (offset, _) in prompt.match_indices('\n') {
        let next = prompt[offset + 1..].trim_start();
        let numbered = next
            .split_once(". ")
            .is_some_and(|(n, _)| n.parse::<u32>().is_ok());
        if numbered || next.starts_with("- ") || next.starts_with("* ") {
            parts.push(&prompt[start..offset]);
            start = offset + 1;
        }
    }
    parts.push(&prompt[start..]);
    parts
}

pub fn typed_values(prompt: &str) -> Vec<String> {
    let mut values = Vec::new();
    for instruction in instructions(prompt) {
        read_values(instruction, &mut values);
        if values.len() == 8 {
            break;
        }
    }
    values
}

fn read_values(prompt: &str, values: &mut Vec<String>) {
    let mut words = prompt.split_whitespace();
    while let Some(word) = words.next() {
        if !matches!(
            word.to_ascii_lowercase().as_str(),
            "type" | "enter" | "write" | "input"
        ) {
            continue;
        }
        let rest = words.clone().collect::<Vec<_>>().join(" ");
        let rest = rest.strip_prefix("for ").unwrap_or(&rest);
        let text = if let Some(quoted) = rest.strip_prefix('"') {
            quoted.split('"').next().unwrap_or("").to_owned()
        } else {
            let mut phrase = Vec::new();
            for word in rest
                .split_whitespace()
                .take_while(|w| {
                    !matches!(
                        w.to_ascii_lowercase().as_str(),
                        "in" | "into" | "on" | "and" | "then" | "when" | "if"
                    )
                })
                .take(16)
            {
                let clean = word.trim_end_matches(['.', ',', ';', '!']);
                phrase.push(clean);
                if clean != word {
                    break;
                }
            }
            phrase.join(" ")
        };
        if !text.is_empty() && text.len() <= 4096 && !values.contains(&text) {
            values.push(text);
            if values.len() == 8 {
                break;
            }
        }
    }
}

pub fn values(prompt: &str) -> Vec<String> {
    let mut values: Vec<String> = prompt
        .split('"')
        .enumerate()
        .filter(|(index, text)| index % 2 == 1 && !text.is_empty() && text.len() <= 4096)
        .take(8)
        .map(|(_, text)| text.to_owned())
        .collect();
    if !values.is_empty() {
        return values;
    }

    // Extract the user's own words. Quoting also permits punctuation and arbitrary languages.
    let words: Vec<_> = prompt.split_whitespace().collect();
    for (i, verb) in words.iter().enumerate() {
        if !matches!(
            verb.to_ascii_lowercase().as_str(),
            "type" | "enter" | "write" | "with"
        ) {
            continue;
        }
        let mut phrase = vec![];
        for word in words.iter().skip(i + 1).take(16) {
            let clean = word.trim_end_matches(['.', ',', ';', '!']);
            if matches!(
                clean.to_ascii_lowercase().as_str(),
                "into" | "in" | "onto" | "on" | "then" | "and" | "when"
            ) {
                break;
            }
            phrase.push(clean);
            if clean.len() != word.len() {
                break;
            }
        }
        let text = phrase.join(" ");
        if !text.is_empty() && text.len() <= 4096 && !values.contains(&text) {
            values.push(text);
        }
        if values.len() == 8 {
            break;
        }
    }
    values
}
