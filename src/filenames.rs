//! UTF-8 filenames travel in an explicitly percent-encoded ASCII header.
pub fn decode(value: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut source = value.bytes();
    while let Some(byte) = source.next() {
        if byte == b'%' {
            let high = (source.next()? as char).to_digit(16)?;
            let low = (source.next()? as char).to_digit(16)?;
            bytes.push((high * 16 + low) as u8);
        } else {
            if !byte.is_ascii() {
                return None;
            }
            bytes.push(byte);
        }
    }
    let name = String::from_utf8(bytes).ok()?;
    if name.is_empty() || name.chars().any(char::is_control) {
        return None;
    }
    Some(name)
}

pub fn disposition(name: &str) -> String {
    let mut encoded = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(byte as char);
        } else {
            use std::fmt::Write;
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    format!("inline; filename*=UTF-8''{encoded}")
}
