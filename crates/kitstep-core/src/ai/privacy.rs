use regex::Regex;
use std::sync::LazyLock;

static FOLDERS: LazyLock<Vec<(Regex, String)>> = LazyLock::new(|| {
    let mut paths = Vec::new();
    for name in ["TEMP", "TMP", "LOCALAPPDATA", "APPDATA", "USERPROFILE"] {
        if let Ok(path) = std::env::var(name)
            && path.len() > 3
        {
            let path = path.replace('/', "\\");
            let pattern = regex::escape(path.trim_end_matches('\\'));
            let marker = if name == "TMP" { "TEMP" } else { name };
            paths.push((
                pattern.len(),
                Regex::new(&format!(r#"(?i){pattern}(\\|$|[\s"'])"#)).unwrap(),
                format!("%{marker}%$1"),
            ));
        }
    }
    paths.sort_by_key(|x| std::cmp::Reverse(x.0));
    paths.into_iter().map(|(_, r, s)| (r, s)).collect()
});
static PROFILES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(?:[a-z]:[\\/]+users[\\/]+|/(?:home|users)/)[^\\/\r\n"<>]+(?:[\\/]appdata[\\/](?:local[\\/]temp|local|roaming)\b)?"#).unwrap()
});

pub(super) fn redact(s: &str) -> String {
    // Preserve URL separators in public release text.
    let mut text = s.to_owned();
    for (re, replacement) in FOLDERS.iter() {
        text = re.replace_all(&text, replacement.as_str()).into_owned();
    }
    PROFILES
        .replace_all(&text, |caps: &regex::Captures<'_>| {
            let s = caps[0].replace('/', "\\").to_lowercase();
            if s.ends_with("\\appdata\\local\\temp") {
                "%TEMP%"
            } else if s.ends_with("\\appdata\\local") {
                "%LOCALAPPDATA%"
            } else if s.ends_with("\\appdata\\roaming") {
                "%APPDATA%"
            } else {
                "%USERPROFILE%"
            }
        })
        .into_owned()
}
pub(super) fn label(s: &str) -> String {
    let text = redact(s);
    text.rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .trim()
        .chars()
        .take(160)
        .collect()
}
