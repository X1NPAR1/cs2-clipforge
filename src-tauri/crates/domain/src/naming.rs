//! Filename templating and sanitising.

use std::collections::HashMap;

const RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2",
    "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Make `s` safe as a single Windows path component (no separators, no traversal).
pub fn sanitize(s: &str) -> String {
    let mut out: String = s
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c })
        .collect();
    out = out.trim().trim_end_matches(['.', ' ']).to_string();
    while out.contains("..") {
        out = out.replace("..", ".");
    }
    if out.is_empty() {
        out = "_".into();
    }
    if RESERVED.iter().any(|r| out.split('.').next().is_some_and(|stem| stem.eq_ignore_ascii_case(r))) {
        out.insert(0, '_');
    }
    out.chars().take(120).collect()
}

/// Replace `{token}` placeholders; unknown tokens are kept verbatim, then the result is sanitised.
pub fn render_template(template: &str, values: &HashMap<&str, String>) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        match rest[open..].find('}') {
            Some(close) => {
                let key = &rest[open + 1..open + close];
                match values.get(key) {
                    Some(v) => out.push_str(v),
                    None => out.push_str(&rest[open..=open + close]),
                }
                rest = &rest[open + close + 1..];
            }
            None => {
                out.push_str(&rest[open..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    sanitize(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_paths_and_reserved_names() {
        assert_eq!(sanitize("../../etc/passwd"), "._._etc_passwd");
        assert_eq!(sanitize("a:b*c?"), "a_b_c_");
        assert_eq!(sanitize("CON"), "_CON");
        assert_eq!(sanitize("con.mp4"), "_con.mp4");
        assert_eq!(sanitize("  name.  "), "name");
        assert_eq!(sanitize(""), "_");
        assert_eq!(sanitize(&"x".repeat(300)).len(), 120);
    }

    #[test]
    fn renders_tokens() {
        let mut v = HashMap::new();
        v.insert("map", "de_mirage".to_string());
        v.insert("victim", "s1mple/../x".to_string());
        assert_eq!(render_template("{map}_{victim}_{nope}", &v), "de_mirage_s1mple_._x_{nope}");
    }
}
