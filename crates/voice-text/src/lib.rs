//! Pure transcript normalization shared by voice consumers.
//!
//! Punctuation inference and AI polishing are intentionally separate stages:
//! they can use different models, providers, network policies, and opt-in
//! settings. This crate only makes model output safe to display and commit.

fn is_cjk(character: char) -> bool {
    matches!(
        character,
        '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'
    )
}

fn is_cjk_punctuation(character: char) -> bool {
    matches!(
        character,
        '，' | '。'
            | '！'
            | '？'
            | '；'
            | '：'
            | '、'
            | '（'
            | '）'
            | '《'
            | '》'
            | '〈'
            | '〉'
            | '【'
            | '】'
            | '「'
            | '」'
            | '『'
            | '』'
            | '“'
            | '”'
            | '‘'
            | '’'
    )
}

fn strip_angle_tags(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        output.push_str(&rest[..open]);
        match rest[open..].find('>') {
            Some(close) => rest = &rest[open + close + 1..],
            None => {
                rest = "";
                break;
            }
        }
    }
    output.push_str(rest);
    output
}

fn tidy_cjk_spacing(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut output = String::with_capacity(text.len());
    let mut index = 0;
    while index < chars.len() {
        if !chars[index].is_whitespace() {
            output.push(chars[index]);
            index += 1;
            continue;
        }
        let mut next = index;
        while next < chars.len() && chars[next].is_whitespace() {
            next += 1;
        }
        if let (Some(previous), Some(following)) = (output.chars().last(), chars.get(next).copied())
        {
            let ascii_punctuation = matches!(
                following,
                ',' | '.' | '!' | '?' | ';' | ':' | '%' | ')' | ']' | '}'
            );
            let cjk_pair = is_cjk(previous) && is_cjk(following);
            let before_cjk_punctuation = is_cjk(previous) && is_cjk_punctuation(following);
            let after_cjk_punctuation = is_cjk_punctuation(previous)
                && (is_cjk(following) || is_cjk_punctuation(following));
            if !ascii_punctuation && !cjk_pair && !before_cjk_punctuation && !after_cjk_punctuation
            {
                output.push(' ');
            }
        }
        index = next;
    }
    output
}

fn canonical_term(lower: &str) -> Option<&'static str> {
    match lower {
        "api" => Some("API"),
        "json" => Some("JSON"),
        "http" => Some("HTTP"),
        "https" => Some("HTTPS"),
        "html" => Some("HTML"),
        "css" => Some("CSS"),
        "sql" => Some("SQL"),
        "sdk" => Some("SDK"),
        "mb" => Some("MB"),
        "gb" => Some("GB"),
        "kb" => Some("KB"),
        "tb" => Some("TB"),
        "cpu" => Some("CPU"),
        "gpu" => Some("GPU"),
        "url" => Some("URL"),
        "grpc" => Some("gRPC"),
        "github" => Some("GitHub"),
        "python" => Some("Python"),
        "typescript" => Some("TypeScript"),
        "javascript" => Some("JavaScript"),
        "node.js" => Some("Node.js"),
        "docker" => Some("Docker"),
        "kubernetes" => Some("Kubernetes"),
        "redis" => Some("Redis"),
        "websocket" => Some("WebSocket"),
        "react" => Some("React"),
        "linux" => Some("Linux"),
        "macos" => Some("macOS"),
        "windows" => Some("Windows"),
        "ios" => Some("iOS"),
        "android" => Some("Android"),
        "openai" => Some("OpenAI"),
        "chatgpt" => Some("ChatGPT"),
        "codex" => Some("Codex"),
        _ => None,
    }
}

fn is_ascii_term_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '.' | '+' | '#' | '-')
}

fn normalize_tech_terms(text: &str) -> String {
    if !text.chars().any(is_cjk) {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut output = String::with_capacity(text.len());
    let mut index = 0;
    while index < chars.len() {
        if !chars[index].is_ascii_alphanumeric()
            || (index > 0 && is_ascii_term_char(chars[index - 1]))
        {
            output.push(chars[index]);
            index += 1;
            continue;
        }
        let start = index;
        while index < chars.len() && is_ascii_term_char(chars[index]) {
            index += 1;
        }
        let mut end = index;
        while end > start && chars[end - 1] == '.' {
            end -= 1;
        }
        let token: String = chars[start..end].iter().collect();
        if let Some(fixed) = canonical_term(&token.to_ascii_lowercase()) {
            output.push_str(fixed);
        } else {
            output.push_str(&token);
        }
        if end < index {
            output.extend(chars[end..index].iter());
        }
    }
    output
}

/// Strip model control tags and tidy spacing produced by streaming ASR.
///
/// This function is idempotent. It does not add punctuation or perform AI
/// polishing.
pub fn clean_transcript(text: &str) -> String {
    let stripped = strip_angle_tags(text);
    let tidied = tidy_cjk_spacing(stripped.trim());
    normalize_tech_terms(&tidied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_control_tags_and_tidies_chinese_spacing() {
        assert_eq!(
            clean_transcript("<zh>今天我们来测试一下， 看看 API 结果是否准确。 </zh>"),
            "今天我们来测试一下，看看 API 结果是否准确。"
        );
    }

    #[test]
    fn preserves_english_spacing_and_is_idempotent() {
        let input = "The HTTP server uses OpenAI API.";
        let cleaned = clean_transcript(input);
        assert_eq!(cleaned, input);
        assert_eq!(clean_transcript(&cleaned), cleaned);
    }

    #[test]
    fn normalizes_common_terms_only_in_mixed_chinese_text() {
        assert_eq!(
            clean_transcript("打开 Github 上的 json 文件"),
            "打开 GitHub 上的 JSON 文件"
        );
        assert_eq!(clean_transcript("github json"), "github json");
    }
}
