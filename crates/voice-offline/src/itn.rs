use anyhow::{anyhow, Context, Result};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use wetext_rs::{Language, Normalizer, NormalizerConfig, Operator};

const MASK_OPEN: char = '\u{e000}';
const MASK_CLOSE: char = '\u{e001}';

fn valid_fst_dir(dir: &Path) -> bool {
    dir.join("zh/itn/tagger.fst").is_file() && dir.join("zh/itn/verbalizer.fst").is_file()
}

pub(super) fn available(dir: &Path) -> bool {
    valid_fst_dir(dir)
}

pub(super) struct ItnEngine {
    dir: Option<PathBuf>,
    normalizer: Mutex<Option<Normalizer>>,
}

impl ItnEngine {
    pub(super) fn new(dir: Option<PathBuf>) -> Self {
        Self {
            dir,
            normalizer: Mutex::new(None),
        }
    }

    pub(super) fn available(&self) -> bool {
        self.dir.as_deref().is_some_and(valid_fst_dir)
    }

    fn fst_dir(&self) -> Result<&Path> {
        let dir = self
            .dir
            .as_deref()
            .ok_or_else(|| anyhow!("Chinese ITN model files are missing"))?;
        if !valid_fst_dir(dir) {
            return Err(anyhow!("Chinese ITN model files are missing"));
        }
        Ok(dir)
    }

    fn with_normalizer<T>(&self, action: impl FnOnce(&mut Normalizer) -> Result<T>) -> Result<T> {
        let dir = self.fst_dir()?;
        let mut guard = self
            .normalizer
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        if guard.is_none() {
            let config = NormalizerConfig::new()
                .with_lang(Language::Zh)
                .with_operator(Operator::Itn);
            *guard = Some(Normalizer::new(dir, config));
        }
        action(guard.as_mut().expect("ITN normalizer initialized"))
    }

    pub(super) fn prewarm(&self) -> Result<()> {
        self.with_normalizer(|normalizer| {
            normalizer
                .normalize("零")
                .context("failed to load ITN models")?;
            Ok(())
        })
    }

    pub(super) fn normalize(&self, text: &str) -> Result<String> {
        let masked = mask_weak_numbers(text);
        if !masked.has_strong {
            return Ok(text.to_string());
        }
        let mut output = self.with_normalizer(|normalizer| {
            normalizer
                .normalize(&masked.text)
                .context("Chinese ITN normalization failed")
        })?;
        for (index, original) in masked.replacements.iter().enumerate() {
            output = output.replace(&placeholder(index), original);
        }
        Ok(output)
    }
}

struct MaskedText {
    text: String,
    replacements: Vec<String>,
    has_strong: bool,
}

fn placeholder(index: usize) -> String {
    let mut suffix = String::new();
    let mut value = index;
    loop {
        suffix.push(char::from(b'A' + (value % 26) as u8));
        value /= 26;
        if value == 0 {
            break;
        }
        value -= 1;
    }
    format!("{MASK_OPEN}{suffix}{MASK_CLOSE}")
}

fn mask_weak_numbers(text: &str) -> MaskedText {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut replacements = Vec::new();
    let mut has_strong = false;
    let mut index = 0;
    while index < chars.len() {
        if !is_number_start(&chars, index) {
            out.push(chars[index]);
            index += 1;
            continue;
        }
        let start = index;
        index += 1;
        while index < chars.len() && is_number_char(chars[index]) {
            index += 1;
        }
        if strong_number(&chars, start, index) {
            has_strong = true;
            out.extend(&chars[start..index]);
        } else {
            let original: String = chars[start..index].iter().collect();
            let key = replacements.len();
            replacements.push(original);
            out.push_str(&placeholder(key));
        }
    }
    MaskedText {
        text: out,
        replacements,
        has_strong,
    }
}

fn is_number_start(chars: &[char], index: usize) -> bool {
    let ch = chars[index];
    cn_digit(ch).is_some()
        || is_scale(ch)
        || matches!(ch, '负' | '負')
        || ((ch == '点' || ch == '點')
            && chars.get(index + 1).is_some_and(|c| cn_digit(*c).is_some()))
}

fn is_number_char(ch: char) -> bool {
    cn_digit(ch).is_some() || is_scale(ch) || matches!(ch, '点' | '點' | '负' | '負')
}

fn cn_digit(ch: char) -> Option<u64> {
    match ch {
        '零' | '〇' | '○' => Some(0),
        '一' | '壹' | '幺' => Some(1),
        '二' | '贰' | '貳' | '两' | '兩' => Some(2),
        '三' | '叁' | '參' => Some(3),
        '四' | '肆' => Some(4),
        '五' | '伍' => Some(5),
        '六' | '陆' | '陸' => Some(6),
        '七' | '柒' => Some(7),
        '八' | '捌' => Some(8),
        '九' | '玖' => Some(9),
        _ => None,
    }
}

fn is_scale(ch: char) -> bool {
    matches!(
        ch,
        '十' | '拾' | '百' | '佰' | '千' | '仟' | '万' | '萬' | '亿' | '億'
    )
}

fn text_before(chars: &[char], start: usize, max_chars: usize) -> String {
    let from = start.saturating_sub(max_chars);
    chars[from..start].iter().collect()
}

fn preceding_ascii_word(chars: &[char], start: usize) -> Option<String> {
    let mut end = start;
    while end > 0 && chars[end - 1].is_whitespace() {
        end -= 1;
    }
    let mut begin = end;
    while begin > 0
        && (chars[begin - 1].is_ascii_alphanumeric() || matches!(chars[begin - 1], '.' | '-' | '_'))
    {
        begin -= 1;
    }
    (begin < end).then(|| {
        chars[begin..end]
            .iter()
            .collect::<String>()
            .to_ascii_lowercase()
    })
}

fn has_decimal(number: &[char]) -> bool {
    number
        .windows(2)
        .any(|pair| matches!(pair[0], '点' | '點') && cn_digit(pair[1]).is_some())
}

fn strong_number(chars: &[char], start: usize, end: usize) -> bool {
    let number = &chars[start..end];
    let before = text_before(chars, start, 24);
    let after_start = skip_spaces(chars, end);
    let after: String = chars[after_start..].iter().take(8).collect();
    let ascii_word = preceding_ascii_word(chars, start);

    if before.ends_with("百分之")
        || before.ends_with("千分之")
        || before.ends_with("万分之")
        || before.ends_with('第')
        || before.ends_with("分之")
    {
        return true;
    }
    if after.starts_with("分之") || after.starts_with("个百分点") {
        return true;
    }
    if !number
        .iter()
        .any(|ch| cn_digit(*ch).is_some() || is_scale(*ch))
    {
        return false;
    }
    if matches!(
        ascii_word.as_deref(),
        Some(
            "version"
                | "ver"
                | "v"
                | "python"
                | "node"
                | "node.js"
                | "npm"
                | "http"
                | "https"
                | "ios"
                | "ipados"
                | "macos"
                | "windows"
                | "android"
                | "chrome"
        )
    ) {
        return true;
    }
    if has_decimal(number) {
        return true;
    }
    if number
        .last()
        .is_some_and(|ch| matches!(ch, '万' | '萬' | '亿' | '億'))
        && number[..number.len().saturating_sub(1)]
            .iter()
            .any(|ch| cn_digit(*ch).is_some() || matches!(ch, '十' | '拾'))
    {
        return true;
    }
    if after.starts_with('下') && number == ['零'] {
        return true;
    }
    if phone_like_context(&before)
        && number.iter().filter(|ch| cn_digit(**ch).is_some()).count() >= 4
    {
        return true;
    }
    if let Some((unit, unit_start)) = unit_after(chars, after_start) {
        let unit_end = unit_start + unit.chars().count();
        if unit_allowed(chars, start, number, unit, unit_end) {
            return true;
        }
    }
    false
}

fn skip_spaces(chars: &[char], mut index: usize) -> usize {
    while index < chars.len() && chars[index].is_whitespace() {
        index += 1;
    }
    index
}

fn phone_like_context(before: &str) -> bool {
    [
        "电话",
        "手机",
        "号码",
        "热线",
        "传真",
        "邮编",
        "身份证",
        "账号",
        "账户",
        "密码",
        "验证码",
        "编号",
        "订单",
        "车牌",
        "航班",
        "房间",
        "IP",
        "地址",
    ]
    .iter()
    .any(|word| before.contains(word))
}

fn unit_after(chars: &[char], index: usize) -> Option<(&'static str, usize)> {
    const UNITS: &[&str] = &[
        "公里每小时",
        "公里/小时",
        "米每秒",
        "米/秒",
        "平方公里",
        "平方米",
        "平方厘米",
        "立方米",
        "立方厘米",
        "摄氏度",
        "华氏度",
        "千兆赫",
        "个百分点",
        "千瓦时",
        "个星期",
        "个月",
        "毫米",
        "厘米",
        "千米",
        "公里",
        "英里",
        "英尺",
        "英寸",
        "公斤",
        "千克",
        "毫克",
        "毫升",
        "毫秒",
        "微秒",
        "纳秒",
        "秒钟",
        "分钟",
        "小时",
        "毫安",
        "毫伏",
        "兆赫",
        "千赫",
        "赫兹",
        "千瓦",
        "兆瓦",
        "分贝",
        "人民币",
        "美元",
        "欧元",
        "英镑",
        "日元",
        "港元",
        "港币",
        "韩元",
        "卢比",
        "公斤",
        "平方",
        "立方",
        "MB/s",
        "KB/s",
        "Mbps",
        "Gbps",
        "MHz",
        "GHz",
        "kHz",
        "km/h",
        "mph",
        "kg",
        "km",
        "cm",
        "mm",
        "ml",
        "ms",
        "Hz",
        "MB",
        "GB",
        "KB",
        "TB",
        "秒",
        "年",
        "月",
        "日",
        "号",
        "时",
        "分钟",
        "元",
        "块",
        "角",
        "毛",
        "分",
        "度",
        "克",
        "斤",
        "吨",
        "升",
        "米",
        "码",
        "亩",
        "公顷",
        "瓦",
        "伏",
        "安",
        "焦",
        "卡",
        "岁",
        "倍",
        "层",
        "页",
        "行",
        "帧",
        "像素",
        "字",
        "条",
        "项",
        "次",
    ];
    let rest: String = chars[index..].iter().collect();
    UNITS
        .iter()
        .copied()
        .find(|unit| rest.starts_with(unit))
        .map(|unit| (unit, index))
}

fn unit_allowed(
    chars: &[char],
    number_start: usize,
    number: &[char],
    unit: &str,
    unit_end: usize,
) -> bool {
    let after = chars.get(unit_end).copied();
    let tail: String = chars[unit_end..].iter().take(4).collect();
    let tail_ok = tail.starts_with("以上")
        || tail.starts_with("以下")
        || tail.starts_with("左右")
        || tail.starts_with("以外");
    let boundary = after.is_none()
        || after
            .is_some_and(|ch| ch.is_whitespace() || is_cjk_punct(ch) || ch.is_ascii_punctuation());
    let digit_count = number.iter().filter(|ch| cn_digit(**ch).is_some()).count();
    let clear_measure = has_decimal(number) || digit_count >= 2;

    match unit {
        "块" | "角" | "毛" | "分" => {
            if after.is_some_and(|ch| cn_digit(ch).is_some() || matches!(ch, '钱' | '多'))
                || tail_ok
            {
                return true;
            }
            if !boundary {
                return false;
            }
            let before = text_before(chars, number_start, 16);
            [
                "价格", "金额", "费用", "成本", "工资", "预算", "折扣", "钱", "元",
            ]
            .iter()
            .any(|word| before.contains(word))
        }
        "度" | "摄氏度" | "华氏度" => {
            if matches!(unit, "摄氏度" | "华氏度") {
                return true;
            }
            let before = text_before(chars, number_start, 16);
            let context = [
                "温度", "气温", "体温", "零下", "角度", "纬度", "经度", "北纬", "东经", "天气",
                "空调", "发烧", "水温", "油温", "高温", "低温", "摄氏", "华氏",
            ]
            .iter()
            .any(|word| before.contains(word));
            context || clear_measure || after.is_some_and(|ch| cn_digit(ch).is_some()) || tail_ok
        }
        _ => true,
    }
}

fn is_cjk_punct(ch: char) -> bool {
    matches!(
        ch,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_clear_values_with_wetext_and_preserves_ambiguous_digits() {
        let engine = ItnEngine::new(Some(crate::bundled_itn_dir()));
        let cases = [
            ("一点二，二点三。", "1.2，2.3。"),
            (
                "这个 bug 的修复在 version 二点一里面",
                "这个 bug 的修复在 version 2.1里面",
            ),
            ("Python 三点一二已经发布了。", "Python 3.12已经发布了。"),
            ("内存占用是五百一十二 MB", "内存占用是512 MB"),
            ("延迟是二十三毫秒", "延迟是23ms"),
            ("延迟是五十四毫秒", "延迟是54ms"),
            ("等待三十秒", "等待30s"),
            ("增长率是百分之十二点五", "增长率是12.5%"),
            ("订单金额九百八十七点六五元", "订单金额¥987.65"),
            ("折扣后价格是三百六十五块五", "折扣后价格是365块五"),
            ("人口是十四亿", "人口是14亿"),
            ("七十八点九度", "78.9°"),
            ("三十六点五度", "36.5°"),
            ("三十七摄氏度", "37°C"),
            ("三十七点五华氏度", "37.5°F"),
            ("温度是零下三度", "温度是零下3°"),
            ("三点五公里", "3.5km"),
            (
                "一二三四五，上山打老虎，五六七八九，老虎不在家。",
                "一二三四五，上山打老虎，五六七八九，老虎不在家。",
            ),
            ("三三两两", "三三两两"),
            ("七七八八", "七七八八"),
            ("一五一十", "一五一十"),
            ("万一出错了", "万一出错了"),
            ("十分重要", "十分重要"),
            ("一块儿去", "一块儿去"),
            ("一度以为", "一度以为"),
            ("三度尝试", "三度尝试"),
            ("三角形的一角", "三角形的一角"),
            ("今天是二零二六年十二月二十九日", "今天是2026/12/29"),
            ("十点三十分", "10:30"),
            ("百分之五十", "50%"),
            ("增长率提高了十五个百分点", "增长率提高了15个百分点"),
            ("三分之一的人", "1/3的人"),
            ("IP 地址是一九二点一六八点一点一", "IP 地址是192.168.1.1"),
            ("电话号码是幺三八零零一三八零零零", "电话号码是13800138000"),
            ("第一名", "第1名"),
        ];
        for (input, expected) in cases {
            assert_eq!(engine.normalize(input).unwrap(), expected, "input={input}");
        }
    }

    #[test]
    fn masks_text_without_loading_when_no_strong_number_exists() {
        assert!(!mask_weak_numbers("一二三四五").has_strong);
        let engine = ItnEngine::new(Some(crate::bundled_itn_dir()));
        assert_eq!(engine.normalize("一二三四五").unwrap(), "一二三四五");
    }
}
