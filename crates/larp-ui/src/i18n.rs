//! Simplified Chinese translations for strings drawn through the UI painter.
//!
//! English is the source language: the code keeps writing English literals and
//! the embedded table maps them to Chinese. Entries containing `{0}`, `{1}`, ...
//! are templates matched against formatted strings. A miss returns the source
//! unchanged.

use std::{
    borrow::Cow,
    collections::HashMap,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

const ZH_CN_TSV: &str = include_str!("../locales/zh-CN-ui.tsv");

static ZH_CN: AtomicBool = AtomicBool::new(false);

struct Template {
    parts: Vec<&'static str>,
    zh: &'static str,
}

struct Tables {
    exact: HashMap<&'static str, &'static str>,
    templates: Vec<Template>,
}

fn parse_template(key: &'static str, zh: &'static str) -> Option<Template> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut next = 0usize;
    let mut found = false;
    let bytes = key.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > i + 1 && j < bytes.len() && bytes[j] == b'}' {
                let index: usize = key[i + 1..j].parse().ok()?;
                if index != next {
                    return None;
                }
                parts.push(&key[start..i]);
                next += 1;
                found = true;
                i = j + 1;
                start = i;
                continue;
            }
        }
        i += 1;
    }
    if !found {
        return None;
    }
    parts.push(&key[start..]);
    Some(Template { parts, zh })
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut exact = HashMap::new();
        let mut templates = Vec::new();
        for line in ZH_CN_TSV.lines() {
            let line = line.trim_end_matches('\r');
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((en, zh)) = line.split_once('\t') else {
                continue;
            };
            if en.is_empty() || zh.is_empty() {
                continue;
            }
            if en.contains('{') {
                if let Some(template) = parse_template(en, zh) {
                    templates.push(template);
                    continue;
                }
            }
            exact.insert(en, zh);
        }
        templates.sort_by(|a, b| {
            let lit = |t: &Template| t.parts.iter().map(|p| p.len()).sum::<usize>();
            lit(b)
                .cmp(&lit(a))
                .then_with(|| b.parts[0].len().cmp(&a.parts[0].len()))
                .then_with(|| b.parts.len().cmp(&a.parts.len()))
        });
        Tables { exact, templates }
    })
}

fn normalize(tag: &str) -> Option<&'static str> {
    let tag = tag.trim().split(['.', '@']).next().unwrap_or_default();
    let tag = if tag.contains('_') { tag.replace('_', "-") } else { tag.to_string() };
    let tag = tag.to_ascii_lowercase();
    if tag == "zh"
        || tag == "zh-cn"
        || tag == "zh-hans"
        || tag.starts_with("zh-hans-")
        || tag == "zh-sg"
    {
        Some("zh-CN")
    } else if tag == "en" || tag.starts_with("en-") {
        Some("en")
    } else {
        None
    }
}

#[cfg(windows)]
fn system_languages() -> Vec<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserPreferredUILanguages(
            flags: u32,
            count: *mut u32,
            names: *mut u16,
            size: *mut u32,
        ) -> i32;
    }

    const MUI_LANGUAGE_NAME: u32 = 8;
    let (mut count, mut size) = (0, 0);
    // SAFETY: a null buffer queries the required count of UTF-16 units.
    if unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, std::ptr::null_mut(), &mut size) }
        == 0
    {
        return Vec::new();
    }
    let mut names = vec![0; size as usize];
    // SAFETY: the UTF-16 output buffer contains size units.
    if unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, names.as_mut_ptr(), &mut size) }
        == 0
    {
        return Vec::new();
    }
    names
        .split(|&unit| unit == 0)
        .take_while(|tag| !tag.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

#[cfg(not(windows))]
fn system_languages() -> Vec<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|key| std::env::var(key).ok().filter(|tag| !tag.is_empty()))
        .into_iter()
        .collect()
}

fn init() {
    let explicit = std::env::var("LARP_LANGUAGE").ok();
    let chosen = match explicit.as_deref().map(str::trim) {
        Some(tag) if !tag.is_empty() && !tag.eq_ignore_ascii_case("auto") && !tag.eq_ignore_ascii_case("system") => {
            normalize(tag).unwrap_or("en")
        }
        _ => system_languages().iter().find_map(|tag| normalize(tag)).unwrap_or("en"),
    };
    ZH_CN.store(chosen == "zh-CN", Ordering::Release);
}

fn ensure_init() {
    static INIT: OnceLock<()> = OnceLock::new();
    INIT.get_or_init(init);
}

pub fn active() -> bool {
    ensure_init();
    ZH_CN.load(Ordering::Acquire)
}

/// Whether a character is a wide CJK / full-width glyph that can wrap alone.
pub fn is_wide(c: char) -> bool {
    matches!(
        c as u32,
        0x1100..=0x115F
            | 0x2E80..=0x303E
            | 0x3040..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x20000..=0x2FFFD
    )
}

/// Switches the active language at runtime.
pub fn set_language(tag: Option<&str>) {
    let _ = ensure_init();
    let chosen = match tag.map(str::trim).filter(|tag| !tag.is_empty()) {
        Some(tag) if !tag.eq_ignore_ascii_case("auto") && !tag.eq_ignore_ascii_case("system") => {
            normalize(tag).unwrap_or("en")
        }
        _ => system_languages().iter().find_map(|tag| normalize(tag)).unwrap_or("en"),
    };
    ZH_CN.store(chosen == "zh-CN", Ordering::Release);
}

fn match_template<'a>(template: &Template, s: &'a str) -> Option<Vec<&'a str>> {
    let parts = &template.parts;
    let count = parts.len() - 1;
    if !s.starts_with(parts[0]) || !s.ends_with(parts[count]) {
        return None;
    }
    let mut pos = parts[0].len();
    let limit = s.len() - parts[count].len();
    if pos > limit {
        return None;
    }
    let mut args = Vec::with_capacity(count);
    for part in &parts[1..count] {
        let found = s[pos..limit].find(part)? + pos;
        args.push(&s[pos..found]);
        pos = found + part.len();
        if pos > limit {
            return None;
        }
    }
    args.push(&s[pos..limit]);
    Some(args)
}

fn fill(template: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some((before, after_open)) = rest.split_once('{') {
        out.push_str(before);
        if let Some((index, after)) = after_open.split_once('}')
            && let Ok(index) = index.parse::<usize>()
            && let Some(arg) = args.get(index)
        {
            out.push_str(arg);
            rest = after;
            continue;
        }
        out.push('{');
        rest = after_open;
    }
    out.push_str(rest);
    out
}

/// Translates a UI string; unknown strings and English return the input unchanged.
pub fn tr<'a>(s: &'a str) -> Cow<'a, str> {
    if s.is_empty() || !active() {
        return Cow::Borrowed(s);
    }
    let tables = tables();
    if let Some(zh) = tables.exact.get(s) {
        return Cow::Borrowed(zh);
    }
    for template in &tables.templates {
        if let Some(args) = match_template(template, s) {
            return Cow::Owned(fill(template.zh, &args));
        }
    }
    Cow::Borrowed(s)
}
