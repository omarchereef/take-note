//! Makes a page copied from another program fit for a note: only known tags and simple looks stay.
const KEEP: [&str; 28] = ["p", "div", "br", "b", "strong", "i", "em", "u", "s", "strike", "del", "h1", "h2", "h3", "ul", "ol", "li", "blockquote", "pre", "code", "a", "img", "span", "sub", "sup", "hr", "table", "tr"];

const BLOCK: [&str; 13] = ["p", "div", "h1", "h2", "h3", "ul", "ol", "li", "blockquote", "pre", "table", "tr", "td"];

fn attr(tag: &str, name: &str) -> Option<String> {
    let low = tag.to_ascii_lowercase();
    let mut from = 0;
    loop {
        let i = from + low[from..].find(name)?;
        from = i + name.len();
        if !low[..i].ends_with(|c: char| c.is_whitespace() || c == '"' || c == '\'') { continue }
        let Some(rest) = tag[from..].trim_start().strip_prefix('=') else { continue };
        let rest = rest.trim_start();
        return Some(match rest.chars().next()? { q @ ('"' | '\'') => rest[1..].split(q).next()?.into(), _ => rest.split(|c: char| c.is_whitespace() || c == '>').next()?.into() });
    }
}
/// `&#1234;` and names that the note format does not use become letters.
fn letters(s: &str) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.char_indices().take(12).find(|c| c.1 == ';').map(|c| c.0);
        let c = end.and_then(|e| {
            let n = &rest[1..e];
            if let Some(d) = n.strip_prefix('#') { d.strip_prefix(['x', 'X']).map_or(d.parse().ok(), |h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32) }
            else { Some(match n { "mdash" => '—', "ndash" => '–', "hellip" => '…', "laquo" => '«', "raquo" => '»', "ldquo" => '“', "rdquo" => '”', "lsquo" => '‘', "rsquo" => '’', "bull" => '•', "middot" => '·', "copy" => '©', "reg" => '®', "trade" => '™', "deg" => '°', "times" => '×', "euro" => '€', "apos" => '\'', "zwnj" => '\u{200c}', "zwj" => '\u{200d}', "lrm" => '\u{200e}', "rlm" => '\u{200f}', _ => return None }) }
        });
        match (c, end) {
            (Some(c), Some(e)) => { match c { '<' => out.push_str("&lt;"), '>' => out.push_str("&gt;"), '&' => out.push_str("&amp;"), c => out.push(c) } rest = &rest[e + 1..]; }
            _ => { out.push('&'); rest = &rest[1..]; }
        }
    }
    out + rest
}

pub fn clean(html: &str) -> String {
    // what Windows puts around the copied part
    let part = match (html.find("<!--StartFragment"), html.find("<!--EndFragment")) { (Some(a), Some(b)) if a < b => { let s = &html[a..b]; &s[s.find("-->").map_or(0, |i| i + 3)..] } _ => html };
    let mut out = String::new();
    let mut rest = part;
    let mut pre = 0;
    let mut open: Vec<(String, Option<&'static str>)> = vec![]; // a tag as it came and what it became
    while !rest.is_empty() {
        let a = rest.find('<').unwrap_or(rest.len());
        let words = letters(&rest[..a]);
        if pre > 0 { out.push_str(&words); } else {
            for c in words.chars() { if matches!(c, '\n' | '\r' | '\t' | ' ') { if !out.ends_with([' ', '\n']) && !out.is_empty() { out.push(' '); } } else { out.push(c); } }
        }
        rest = &rest[a..];
        if rest.is_empty() { break }
        if rest.starts_with("<!--") { rest = rest.find("-->").map_or("", |i| &rest[i + 3..]); continue }
        let Some(b) = rest.find('>') else { break };
        let tag = &rest[1..b];
        rest = &rest[b + 1..];
        let close = tag.starts_with('/');
        let name = tag.trim_start_matches('/').split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("").to_ascii_lowercase();
        if !close && matches!(name.as_str(), "style" | "script" | "head" | "title" | "xml" | "svg") {
            let end = format!("</{name}");
            rest = rest.to_ascii_lowercase().find(&end).map_or("", |i| { let r = &rest[i..]; r.find('>').map_or("", |j| &r[j + 1..]) });
            continue;
        }
        if close {
            let Some(i) = open.iter().rposition(|o| o.0 == name) else { continue };
            for (n, t) in open.drain(i..).rev() { if let Some(t) = t { if BLOCK.contains(&t) && t != "pre" { while out.ends_with(' ') { out.pop(); } } out.push_str(&format!("</{t}>")); } if n == "pre" { pre -= 1; } }
            continue;
        }
        let to: Option<&'static str> = match name.as_str() { "h4" | "h5" | "h6" => Some("h3"), "font" => Some("span"), "td" | "th" => Some("td"), n => KEEP.iter().find(|k| **k == n).copied() };
        let mut a = String::new();
        let mut keep = |k: &str, v: &str| a.push_str(&format!(" {k}=\"{}\"", v.replace('"', "&quot;").replace('<', "&lt;")));
        let class = attr(tag, "class").unwrap_or_default();
        let has = |c: &str| class.split_whitespace().any(|x| x == c);
        let to = match (name.as_str(), to) {
            ("a", t) => { let h = attr(tag, "href").unwrap_or_default(); let l = h.to_ascii_lowercase(); if ["http:", "https:", "mailto:"].iter().any(|p| l.starts_with(p)) { keep("href", &h); t } else { None } }
            ("img", _) => {
                let src = attr(tag, "src").unwrap_or_default();
                if !(src.starts_with("tnasset://") || src.starts_with("data:image/")) { continue }
                keep("src", &src);
                if has("sketch") { keep("class", "sketch"); }
                if attr(tag, "data-sketch").is_some() { keep("data-sketch", "1"); }
                if let Some(w) = attr(tag, "style").and_then(|s| s.split(';').find_map(|d| d.trim().strip_prefix("width:").map(|w| w.trim().to_string()))) { keep("style", &format!("width:{w}")); }
                Some("img")
            }
            ("li", t) => { if let Some(c) = attr(tag, "data-checked") { keep("data-checked", &c); } t }
            ("ul", t) => { if has("checklist") { keep("class", "checklist"); } t }
            ("table", t) => { keep("class", if has("no-header") { "tn-table no-header" } else { "tn-table" }); t }
            ("blockquote", t) => { if has("callout") { keep("class", "callout"); keep("data-icon", &attr(tag, "data-icon").unwrap_or("💡".into())); } t }
            ("span" | "font", t) => {
                let mut css = vec![];
                let style = attr(tag, "style").unwrap_or_default();
                let get = |k: &str| style.split(';').find_map(|d| { let (a, v) = d.split_once(':')?; (a.trim().eq_ignore_ascii_case(k)).then(|| v.trim().to_string()) });
                if let Some(c) = get("color").or(attr(tag, "color")) { css.push(format!("color:{c}")); }
                if let Some(c) = get("background-color").filter(|c| c != "transparent") { css.push(format!("background-color:{c}")); }
                if get("font-weight").is_some_and(|w| w == "bold" || w.parse::<u32>().is_ok_and(|w| w >= 600)) { css.push("font-weight:700".into()); }
                if get("font-style").as_deref() == Some("italic") { css.push("font-style:italic".into()); }
                if css.is_empty() { None } else { keep("style", &css.join(";")); t }
            }
            (_, t) => t,
        };
        if let (Some(d), Some(_)) = (attr(tag, "data-dir").filter(|d| d == "rtl" || d == "ltr"), to) { a.push_str(&format!(" data-dir=\"{d}\"")); }
        if let Some(t) = to { while (BLOCK.contains(&t) || t == "hr") && pre == 0 && out.ends_with(' ') { out.pop(); } out.push_str(&format!("<{t}{a}>")); }
        if name == "pre" { pre += 1; }
        if !matches!(name.as_str(), "br" | "img" | "hr" | "meta" | "link" | "input" | "col" | "wbr" | "base") && !tag.ends_with('/') && !tag.starts_with(['!', '?']) { open.push((name, to)); }
    }
    for (_, t) in open.into_iter().rev() { if let Some(t) = t { out.push_str(&format!("</{t}>")); } }
    out.trim().into()
}
/// Wraps a page for the clipboard ("HTML Format").
pub fn wrap(html: &str) -> String {
    let (head, tail) = ("<html><body><!--StartFragment-->", "<!--EndFragment--></body></html>");
    let info = |a: usize, b: usize, c: usize, d: usize| format!("Version:0.9\r\nStartHTML:{a:010}\r\nEndHTML:{b:010}\r\nStartFragment:{c:010}\r\nEndFragment:{d:010}\r\n");
    let n = info(0, 0, 0, 0).len();
    info(n, n + head.len() + html.len() + tail.len(), n + head.len(), n + head.len() + html.len()) + head + html + tail
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn foreign_pages() {
        assert_eq!(clean("Version:0.9\r\n<html><head><style>p{}</style></head><body>\r\n<!--StartFragment--><p class=MsoNormal style='margin:0'>a&#1576;&nbsp;b\r\nc<o:p></o:p></p><H4>t</H4><script>x<y</script><a href=\"javascript:x\">l</a><img src=\"http://t/x.png\"><!--EndFragment--></body>"), "<p>aب&nbsp;b c</p><h3>t</h3>l");
        assert_eq!(clean("<span style=\"font-family:x\">a</span> <span style=\"color:red;font-weight:700\">b</span><b>c"), "a <span style=\"color:red;font-weight:700\">b</span><b>c</b>");
        assert_eq!(clean("<ul class=\"checklist\">\n <li data-checked=\"true\">a</li>\n</ul><pre>x\n  y</pre>"), "<ul class=\"checklist\"><li data-checked=\"true\">a</li></ul><pre>x\n  y</pre>");
        assert_eq!(clean("a &#60;b&#62; <i>x</p></i>"), "a &lt;b&gt; <i>x</i>");
    }
    #[test]
    fn our_own_copies_come_back() { let h = "<p>مرحبا <b>x</b></p>"; assert_eq!(clean(&wrap(h)), h); let w = wrap(h); let n = |k: &str| w[w.find(k).unwrap() + k.len()..][..10].parse::<usize>().unwrap(); assert_eq!(&w[n("StartFragment:")..n("EndFragment:")], h); }
}
