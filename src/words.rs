//! The words of the interface, English and Arabic: one line for each in assets/words.txt, as key, English and Arabic with tabs between.
pub fn word(key: &str, ar: bool) -> &'static str {
    static ALL: std::sync::OnceLock<std::collections::HashMap<&str, (&str, &str)>> = std::sync::OnceLock::new();
    let all = ALL.get_or_init(|| include_str!("../assets/words.txt").lines().filter_map(|l| { let mut p = l.split('\t'); Some((p.next()?, (p.next()?, p.next()?))) }).collect());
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
