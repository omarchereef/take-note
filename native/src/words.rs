//! The words of the web interface, English and Arabic.
/// Every other word comes from the list of the web interface.
pub fn word(key: &str, ar: bool) -> &'static str {
    static ALL: std::sync::OnceLock<std::collections::HashMap<&str, (&str, &str)>> = std::sync::OnceLock::new();
    let all = ALL.get_or_init(|| {
        let file: &'static str = include_str!("../../renderer/i18n.js");
        let (en, rest) = file.split_once("\n  ar: {").unwrap_or((file, ""));
        let mut all = std::collections::HashMap::new();
        for (part, ar) in [(en, false), (rest.split("\n  }").next().unwrap_or(""), true)] {
            let mut s = part;
            while let Some(i) = s.find(": ") {
                let key = s[..i].rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_').next().unwrap_or("");
                s = &s[i + 2..];
                let Some(q) = s.chars().next().filter(|c| matches!(c, '\'' | '"')) else { continue };
                let Some(end) = s[1..].find(q) else { break };
                let e = all.entry(key).or_insert(("", ""));
                if ar { e.1 = &s[1..end + 1] } else { e.0 = &s[1..end + 1] }
                s = &s[end + 2..];
            }
        }
        all
    });
    all.get(key).map_or("", |w| if ar && !w.1.is_empty() { w.1 } else { w.0 })
}

#[cfg(test)]
mod tests {
    use super::word;
    #[test]
    fn words() {
        assert_eq!((word("dontSave", false), word("dontSave", true)), ("Don't save", "عدم الحفظ"));
        assert_eq!((word("newGroup", true), word("updateError", false)), ("مجموعة جديدة", "Update failed: {0}"));
        assert_eq!((word("undoAction", true), word("exit", false), word("supportThanks", true).is_empty()), ("تراجع", "Exit", false));
    }
}
