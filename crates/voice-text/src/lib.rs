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

/// One optional post-ASR stage such as punctuation restoration or AI polishing.
pub trait TextTransform {
    fn name(&self) -> &'static str;
    fn transform(&self, text: &str) -> Result<String, String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageFailure {
    pub stage: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostProcessResult {
    pub text: String,
    pub applied_stages: Vec<&'static str>,
    pub failures: Vec<StageFailure>,
}

/// Ordered text post-processing: cleanup, optional punctuation, optional polish.
///
/// Cleanup always runs first. A failing or empty optional stage preserves the
/// previous text and records the failure without blocking later stages.
pub struct PostProcessPipeline<'a> {
    punctuation: Option<&'a dyn TextTransform>,
    polish: Option<&'a dyn TextTransform>,
}

impl<'a> Default for PostProcessPipeline<'a> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> PostProcessPipeline<'a> {
    pub fn new() -> Self {
        Self {
            punctuation: None,
            polish: None,
        }
    }

    pub fn with_punctuation(mut self, stage: &'a dyn TextTransform) -> Self {
        self.punctuation = Some(stage);
        self
    }

    pub fn with_polish(mut self, stage: &'a dyn TextTransform) -> Self {
        self.polish = Some(stage);
        self
    }

    pub fn run(&self, raw: &str) -> PostProcessResult {
        let mut text = clean_transcript(raw);
        let mut applied_stages = Vec::new();
        let mut failures = Vec::new();
        if text.is_empty() {
            return PostProcessResult {
                text,
                applied_stages,
                failures,
            };
        }
        for stage in [self.punctuation, self.polish].into_iter().flatten() {
            match stage.transform(&text) {
                Ok(next) if !next.trim().is_empty() => {
                    text = next;
                    applied_stages.push(stage.name());
                }
                Ok(_) => failures.push(StageFailure {
                    stage: stage.name(),
                    message: "stage returned empty text".to_string(),
                }),
                Err(message) => failures.push(StageFailure {
                    stage: stage.name(),
                    message,
                }),
            }
        }
        PostProcessResult {
            text,
            applied_stages,
            failures,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct MockStage {
        name: &'static str,
        calls: RefCell<Vec<String>>,
        result: Result<String, String>,
    }

    impl MockStage {
        fn returns(name: &'static str, output: &str) -> Self {
            Self {
                name,
                calls: RefCell::new(Vec::new()),
                result: Ok(output.to_string()),
            }
        }

        fn fails(name: &'static str, message: &str) -> Self {
            Self {
                name,
                calls: RefCell::new(Vec::new()),
                result: Err(message.to_string()),
            }
        }

        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    impl TextTransform for MockStage {
        fn name(&self) -> &'static str {
            self.name
        }

        fn transform(&self, text: &str) -> Result<String, String> {
            self.calls.borrow_mut().push(text.to_string());
            self.result.clone()
        }
    }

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

    #[test]
    fn runs_cleanup_punctuation_and_polish_in_order() {
        let punctuation = MockStage::returns("punctuation", "<zh>你好， 世界。");
        let polish = MockStage::returns("polish", "你好，世界！");
        let result = PostProcessPipeline::new()
            .with_punctuation(&punctuation)
            .with_polish(&polish)
            .run("<zh>你好， 世界 </zh>");
        assert_eq!(result.text, "你好，世界！");
        assert_eq!(result.applied_stages, ["punctuation", "polish"]);
        assert!(result.failures.is_empty());
        assert_eq!(punctuation.calls(), ["你好，世界"]);
        assert_eq!(polish.calls(), ["<zh>你好， 世界。"]);
    }

    #[test]
    fn failing_or_empty_stage_preserves_previous_text() {
        let punctuation = MockStage::fails("punctuation", "model unavailable");
        let polish = MockStage::returns("polish", "   ");
        let result = PostProcessPipeline::new()
            .with_punctuation(&punctuation)
            .with_polish(&polish)
            .run("打开 Github 上的 json 文件");
        assert_eq!(result.text, "打开 GitHub 上的 JSON 文件");
        assert!(result.applied_stages.is_empty());
        assert_eq!(result.failures.len(), 2);
        assert_eq!(result.failures[0].stage, "punctuation");
        assert_eq!(result.failures[0].message, "model unavailable");
        assert_eq!(result.failures[1].stage, "polish");
    }

    #[test]
    fn optional_stages_can_be_disabled_and_empty_input_is_not_forwarded() {
        let punctuation = MockStage::returns("punctuation", "不应调用");
        let plain = PostProcessPipeline::new().run("<zh>  打开 Github </zh>");
        assert_eq!(plain.text, "打开 GitHub");
        assert!(plain.applied_stages.is_empty());
        assert!(plain.failures.is_empty());

        let empty = PostProcessPipeline::new()
            .with_punctuation(&punctuation)
            .run("<zh>   </zh>");
        assert_eq!(empty.text, "");
        assert!(punctuation.calls().is_empty());
    }
}
