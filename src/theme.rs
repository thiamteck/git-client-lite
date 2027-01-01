//! The colors of the editor, in a dark and a light theme. `ui/theme.slint` has the colors of everything else.

use crate::language::Token;
use crate::state::Theme;
use crate::win;

pub struct Colors {
    pub background: u32,
    pub text: u32,
    pub line_number: u32,
    pub blame: u32,
    pub gap: u32,
    pub selection: u32,
    /// The text on it is white.
    pub button: u32,
    /// The background of a changed word.
    pub word: u32,
    pub added: u32,
    pub deleted: u32,
    pub changed: u32,
    pub conflict: u32,
    /// A block that is in another changelist.
    pub other: u32,
    pub comment: u32,
    pub keyword: u32,
    pub string: u32,
    pub number: u32,
    pub name: u32,
    pub meta: u32,
    /// The Windows theme of the scroll bars.
    pub dark: bool,
}

pub static DARK: Colors = Colors {
    background: 0x1e1f22,
    text: 0xbcbec4,
    line_number: 0x4b5059,
    blame: 0x868a91,
    gap: 0x2b2d30,
    selection: 0x214283,
    button: 0x3574f0,
    word: 0x4f7ba3,
    added: 0x294436,
    deleted: 0x484a4a,
    changed: 0x385570,
    conflict: 0x45302b,
    other: 0x33353a,
    comment: 0x7a7e85,
    keyword: 0xcf8e6d,
    string: 0x6aab73,
    number: 0x2aacb8,
    name: 0xc77dbb,
    meta: 0xb3ae60,
    dark: true,
};

pub static LIGHT: Colors = Colors {
    background: 0xffffff,
    text: 0x1f2024,
    line_number: 0xa0a5b5,
    blame: 0x53575f,
    gap: 0xebecf0,
    selection: 0xc3dcfb,
    button: 0x2b66dd,
    word: 0xb8d6f7,
    added: 0xc6ebc6,
    deleted: 0xdcdcdc,
    changed: 0xd8e6f8,
    conflict: 0xffdcd6,
    other: 0xebecf0,
    comment: 0x53575f,
    keyword: 0x0033b3,
    string: 0x05600e,
    number: 0x1543b8,
    name: 0x871094,
    meta: 0x5c5100,
    dark: false,
};

impl Colors {
    pub fn of(light: bool) -> &'static Colors {
        if light { &LIGHT } else { &DARK }
    }

    pub fn token(&self, token: Token) -> u32 {
        match token {
            Token::Comment => self.comment,
            Token::Keyword => self.keyword,
            Token::Text => self.string,
            Token::Number => self.number,
            Token::Name => self.name,
            Token::Meta => self.meta,
        }
    }
}

pub fn is_light(theme: Theme) -> bool {
    match theme {
        Theme::Dark => false,
        Theme::Light => true,
        Theme::Windows => win::apps_are_light(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The contrast of two colors by the rules of WCAG, from 1 to 21.
    fn contrast(one: u32, two: u32) -> f64 {
        let part = |value: u32| {
            let value = (value & 0xff) as f64 / 255.0;
            if value <= 0.03928 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
        };
        let light = |color: u32| 0.2126 * part(color >> 16) + 0.7152 * part(color >> 8) + 0.0722 * part(color) + 0.05;
        (light(one) / light(two)).max(light(two) / light(one))
    }

    fn assert_readable(texts: &[u32], backgrounds: &[u32]) {
        for text in texts {
            for background in backgrounds {
                let contrast = contrast(*text, *background);
                assert!(contrast >= 4.5, "{text:06x} on {background:06x}: {contrast:.2}");
            }
        }
    }

    #[test]
    fn light_text_in_the_editor_is_readable() {
        assert!((contrast(0, 0xffffff) - 21.0).abs() < 0.01);
        let c = &LIGHT;
        assert_readable(
            &[c.text, c.blame, c.comment, c.keyword, c.string, c.number, c.name, c.meta],
            &[c.background, c.added, c.deleted, c.changed, c.conflict, c.other, c.word, c.selection],
        );
        assert_readable(&[0xffffff], &[c.button]);
    }

    #[test]
    fn light_text_in_the_window_is_readable() {
        let source = include_str!("../ui/theme.slint");
        // A line such as `out property <color> text: light ? #000000 : #dfe1e5;`
        let colors = |name: &str| -> Vec<u32> {
            let line = source.lines().find(|line| line.contains(&format!("> {name}: light ? "))).expect(name);
            let light = line.split(" : ").next().unwrap();
            light.split('#').skip(1).map(|color| u32::from_str_radix(&color[..6], 16).unwrap()).collect()
        };
        let all = |names: &[&str]| names.iter().flat_map(|name| colors(name)).collect::<Vec<_>>();
        let texts = all(&["text", "dim", "error", "kinds"]);
        assert_eq!(texts.len(), 10);
        assert_readable(&texts, &all(&["background", "editor", "hover", "selection", "banner"]));
        assert_readable(&all(&["text"]), &all(&["labels"]));
        assert_readable(&all(&["on-primary"]), &all(&["primary"]));
    }
}
