use git_client_lite::text::{Content, Encoding, MAX_SIZE, decode, decode_exact, encode};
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
fn writes_the_same_bytes_again() {
    let files: [(&[u8], Encoding); 4] = [
        ("a\r\n订单\n".as_bytes(), Encoding::Utf8),
        (b"\xEF\xBB\xBFa\n", Encoding::Utf8Bom),
        (b"\xFF\xFEa\0\n\0", Encoding::Utf16Le),
        (b"\xFE\xFF\0a\0\n", Encoding::Utf16Be),
    ];
    for (bytes, encoding) in files {
        let (text, found) = decode_exact(bytes).unwrap();
        assert_eq!(found, encoding);
        assert_eq!(encode(&text, found).unwrap(), bytes);
    }
}

#[test]
fn writes_the_system_code_page_again() {
    // This is "中文" in GBK. Another Windows language can read it as other characters, or refuse it.
    let bytes = b"x \xD6\xD0\xCE\xC4";
    if let Some((text, encoding)) = decode_exact(bytes) {
        assert_eq!(encoding, Encoding::CodePage);
        assert_eq!(encode(&text, encoding).unwrap(), bytes);
    }
}

#[test]
fn refuses_what_it_cannot_write_again() {
    assert_eq!(decode_exact(b"a\0b"), None);
    // Half of a UTF-16 character.
    assert_eq!(decode_exact(b"\xFF\xFEa\0\n"), None);
    // No Windows code page of one or two bytes has this character. With UTF-8 as the code page, it works.
    let stored = encode("\u{1F600}", Encoding::CodePage);
    assert!(stored.is_none_or(|bytes| bytes == "\u{1F600}".as_bytes()));
}

#[test]
fn too_large() {
    assert_eq!(decode(vec![b'a'; MAX_SIZE as usize + 1]), Content::TooLarge);
}
