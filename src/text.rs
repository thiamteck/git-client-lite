use crate::win::{from_system_code_page, to_system_code_page};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Encoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    CodePage,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Text(String),
    Binary,
    TooLarge,
    Missing,
}

pub const MAX_SIZE: u64 = 50 * 1024 * 1024;

pub fn decode(bytes: Vec<u8>) -> Content {
    if bytes.len() as u64 > MAX_SIZE {
        return Content::TooLarge;
    }
    let utf16 = |read: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..].as_chunks::<2>().0.iter().map(|pair| read(*pair)).collect();
        Content::Text(String::from_utf16_lossy(&units))
    };
    match bytes.as_slice() {
        [0xFF, 0xFE, ..] => return utf16(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => return utf16(u16::from_be_bytes),
        _ => {}
    }
    if bytes.contains(&0) {
        return Content::Binary;
    }
    Content::Text(match String::from_utf8(bytes) {
        Ok(text) => text.strip_prefix('\u{FEFF}').map(String::from).unwrap_or(text),
        Err(error) => from_system_code_page(error.as_bytes()),
    })
}

/// Decodes a text that `encode` can turn into the same bytes again.
pub fn decode_exact(bytes: &[u8]) -> Option<(String, Encoding)> {
    // The editor cannot hold a NUL character.
    let Content::Text(text) = decode(bytes.to_vec()) else { return None };
    let encoding = match bytes {
        [0xFF, 0xFE, ..] => Encoding::Utf16Le,
        [0xFE, 0xFF, ..] => Encoding::Utf16Be,
        _ if std::str::from_utf8(bytes).is_err() => Encoding::CodePage,
        [0xEF, 0xBB, 0xBF, ..] => Encoding::Utf8Bom,
        _ => Encoding::Utf8,
    };
    (!text.contains('\0') && encode(&text, encoding).as_deref() == Some(bytes)).then_some((text, encoding))
}

/// Returns nothing if the encoding cannot store the text.
pub fn encode(text: &str, encoding: Encoding) -> Option<Vec<u8>> {
    let utf16 =
        |write: fn(u16) -> [u8; 2]| "\u{FEFF}".encode_utf16().chain(text.encode_utf16()).flat_map(write).collect();
    Some(match encoding {
        Encoding::Utf8 => text.into(),
        Encoding::Utf8Bom => format!("\u{FEFF}{text}").into(),
        Encoding::Utf16Le => utf16(u16::to_le_bytes),
        Encoding::Utf16Be => utf16(u16::to_be_bytes),
        Encoding::CodePage => {
            let bytes = to_system_code_page(text);
            // Windows replaces a character that the code page does not have.
            return (from_system_code_page(&bytes) == text).then_some(bytes);
        }
    })
}
