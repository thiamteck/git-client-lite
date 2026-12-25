use git_client_lite::text::{Content, MAX_SIZE, decode};
use git_client_lite::win::from_system_code_page;

fn text(text: &str) -> Content {
    Content::Text(text.into())
}

#[test]
fn utf8() {
    assert_eq!(decode("文 a\r\n".into()), text("文 a\r\n"));
    assert_eq!(decode(b"\xEF\xBB\xBFa".to_vec()), text("a"));
    assert_eq!(decode(vec![]), text(""));
}

#[test]
fn utf16_with_a_mark() {
    assert_eq!(decode(b"\xFF\xFEa\0\x87\x65".to_vec()), text("a文"));
    assert_eq!(decode(b"\xFE\xFF\0a\x65\x87".to_vec()), text("a文"));
}

#[test]
fn binary() {
    assert_eq!(decode(b"a\0b".to_vec()), Content::Binary);
}

#[test]
fn other_encodings_use_the_system_code_page() {
    // This is "中文" in GBK. The result depends on the Windows language.
    let bytes = b"x \xD6\xD0\xCE\xC4";
    let Content::Text(result) = decode(bytes.to_vec()) else { panic!() };
    assert!(result.starts_with("x ") && result.len() > 2);
    assert_eq!(result, from_system_code_page(bytes));
}

#[test]
fn too_large() {
    assert_eq!(decode(vec![b'a'; MAX_SIZE as usize + 1]), Content::TooLarge);
}
