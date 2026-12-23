//! Plain text files: encoding, line endings, reading and writing.

use serde_json::{json, Value};
use std::{fs, path::Path};

fn name_of(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

pub fn read(p: &Path) -> Result<Value, String> {
    let b = fs::read(p).map_err(|e| e.to_string())?;
    let (raw, encoding, bom) = if let Some(rest) = b.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        (String::from_utf16_lossy(&units), "UTF-16 LE", false)
    } else if let Some(rest) = b.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        (String::from_utf8_lossy(rest).into_owned(), "UTF-8 with BOM", true)
    } else {
        (String::from_utf8_lossy(&b).into_owned(), "UTF-8", false)
    };
    let eol = if raw.contains("\r\n") { "CRLF" } else { "LF" };
    Ok(json!({
        "text": raw.replace("\r\n", "\n"), "encoding": encoding, "eol": eol, "bom": bom,
        "path": p.to_string_lossy(), "name": name_of(p)
    }))
}

pub fn write(p: &Path, text: &str, eol: &str, encoding: &str) -> Result<Value, String> {
    let t = if eol == "CRLF" { text.replace('\n', "\r\n") } else { text.to_string() };
    let bytes = match encoding {
        "UTF-16 LE" => [0xFF, 0xFE].into_iter().chain(t.encode_utf16().flat_map(u16::to_le_bytes)).collect(),
        "UTF-8 with BOM" => [&[0xEF, 0xBB, 0xBF], t.as_bytes()].concat(),
        _ => t.into_bytes(),
    };
    fs::write(p, bytes).map_err(|e| e.to_string())?;
    Ok(json!({ "path": p.to_string_lossy(), "name": name_of(p) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_encoding_round_trips() {
        let p = std::env::temp_dir().join(format!("tn-{}.txt", crate::store::uid()));
        for enc in ["UTF-8", "UTF-8 with BOM", "UTF-16 LE"] {
            for eol in ["LF", "CRLF"] {
                write(&p, "مرحبا\nhello 😀\n", eol, enc).unwrap();
                let r = read(&p).unwrap();
                assert_eq!(r["text"], "مرحبا\nhello 😀\n");
                assert_eq!((r["encoding"].as_str(), r["eol"].as_str()), (Some(enc), Some(eol)));
            }
        }
        fs::remove_file(p).unwrap();
    }
}
