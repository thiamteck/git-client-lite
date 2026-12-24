use crate::win::from_system_code_page;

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
