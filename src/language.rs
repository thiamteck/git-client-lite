/// What a piece of code is. The editor gives each token its color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Token {
    Comment,
    Keyword,
    Text,
    Number,
    Name,
    Meta,
}
use Token::*;

#[derive(Debug)]
pub struct Language {
    extensions: &'static str,
    /// The name of the syntax rules in Lexilla.
    pub lexer: &'static str,
    pub keywords: &'static str,
    /// The style numbers of these rules, from `SciLexer.h`.
    pub styles: &'static [(u8, Token)],
}

/// Finds the language from the file extension.
pub fn language(path: &str) -> Option<&'static Language> {
    let name = path.rsplit('/').next()?.to_lowercase();
    let extension = name.rsplit_once('.')?.1;
    LANGUAGES.iter().find(|language| language.extensions.split(' ').any(|e| e == extension))
}

const C_STYLES: &[(u8, Token)] = &[
    (1, Comment),
    (2, Comment),
    (3, Comment),
    (4, Number),
    (5, Keyword),
    (6, Text),
    (7, Text),
    (9, Meta),
    (12, Text),
    (13, Text),
    (14, Text),
    (15, Comment),
    (17, Comment),
    (18, Comment),
    (20, Text),
    (21, Text),
    (27, Text),
];
const MARKUP_STYLES: &[(u8, Token)] = &[
    (1, Keyword),
    (2, Keyword),
    (3, Name),
    (4, Name),
    (5, Number),
    (6, Text),
    (7, Text),
    (9, Comment),
    (10, Number),
    (11, Keyword),
    (12, Meta),
    (13, Meta),
    (17, Text),
    (19, Text),
    (21, Meta),
];

pub const LANGUAGES: &[Language] = &[
    Language {
        extensions: "java kt kts gradle groovy scala",
        lexer: "cpp",
        keywords: "abstract as assert boolean break byte case catch char class companion const continue data def \
                   default do double else enum extends false final finally float for fun if implements import in \
                   instanceof int interface internal is lateinit long native new null object open override package \
                   permits private protected public record return sealed short static super suspend switch \
                   synchronized this throw throws trait transient true try val var void volatile when where while \
                   with yield",
        styles: C_STYLES,
    },
    Language {
        extensions: "c cc cpp cxx h hh hpp hxx",
        lexer: "cpp",
        keywords: "alignas alignof auto bool break case catch char class concept const constexpr const_cast continue \
                   co_await co_return co_yield decltype default delete do double dynamic_cast else enum explicit \
                   export extern false final float for friend goto if inline int long mutable namespace new noexcept \
                   nullptr operator override private protected public register reinterpret_cast requires return \
                   short signed sizeof static static_assert static_cast struct switch template this thread_local \
                   throw true try typedef typeid typename union unsigned using virtual void volatile wchar_t while",
        styles: C_STYLES,
    },
    Language {
        extensions: "cs",
        lexer: "cpp",
        keywords: "abstract as async await base bool break byte case catch char checked class const continue decimal \
                   default delegate do double else enum event explicit extern false finally fixed float for foreach \
                   get goto if implicit in init int interface internal is lock long namespace new null object \
                   operator out override params partial private protected public readonly record ref required return \
                   sbyte sealed set short sizeof stackalloc static string struct switch this throw true try typeof \
                   uint ulong unchecked unsafe ushort using var virtual void volatile when where while with yield",
        styles: C_STYLES,
    },
    Language {
        extensions: "js jsx mjs cjs ts tsx",
        lexer: "cpp",
        keywords: "abstract any as async await boolean break case catch class const continue debugger declare \
                   default delete do else enum export extends false finally for from function get if implements \
                   import in infer instanceof interface is keyof let namespace never new null number object of \
                   private protected public readonly return satisfies set static string super switch symbol this \
                   throw true try type typeof undefined unknown var void while with yield",
        styles: C_STYLES,
    },
    Language {
        extensions: "go",
        lexer: "cpp",
        keywords: "any bool break byte case chan const continue default defer else error fallthrough false float32 \
                   float64 for func go goto if import int int16 int32 int64 int8 interface iota map nil package \
                   range return rune select string struct switch true type uint uint16 uint32 uint64 uint8 uintptr var",
        styles: C_STYLES,
    },
    Language {
        extensions: "rs slint",
        lexer: "rust",
        keywords: "Self as async await break const continue crate dyn else enum extern false fn for if impl in let \
                   loop match mod move mut pub ref return self static struct super trait true type union unsafe use \
                   where while",
        styles: &[
            (1, Comment),
            (2, Comment),
            (3, Comment),
            (4, Comment),
            (5, Number),
            (6, Keyword),
            (13, Text),
            (14, Text),
            (15, Text),
            (18, Meta),
            (19, Meta),
            (21, Text),
            (22, Text),
            (23, Text),
            (24, Text),
            (25, Text),
        ],
    },
    Language {
        extensions: "py pyw",
        lexer: "python",
        keywords: "False None True and as assert async await break class continue def del elif else except finally \
                   for from global if import in is lambda match nonlocal not or pass raise return try while with yield",
        styles: &[
            (1, Comment),
            (2, Number),
            (3, Text),
            (4, Text),
            (5, Keyword),
            (6, Text),
            (7, Text),
            (12, Comment),
            (13, Text),
            (15, Meta),
            (16, Text),
            (17, Text),
            (18, Text),
            (19, Text),
        ],
    },
    Language { extensions: "xml xsd xsl xslt svg pom csproj", lexer: "xml", keywords: "", styles: MARKUP_STYLES },
    Language { extensions: "html htm vue", lexer: "hypertext", keywords: "", styles: MARKUP_STYLES },
    Language {
        extensions: "css",
        lexer: "css",
        keywords: "",
        styles: &[
            (1, Keyword),
            (2, Name),
            (3, Meta),
            (8, Text),
            (9, Comment),
            (10, Name),
            (12, Meta),
            (13, Text),
            (14, Text),
        ],
    },
    Language {
        extensions: "json",
        lexer: "json",
        keywords: "false null true",
        styles: &[
            (1, Number),
            (2, Text),
            (3, Text),
            (4, Name),
            (5, Text),
            (6, Comment),
            (7, Comment),
            (9, Text),
            (11, Keyword),
        ],
    },
    Language {
        extensions: "yaml yml",
        lexer: "yaml",
        keywords: "false no null true yes",
        styles: &[(1, Comment), (2, Keyword), (3, Keyword), (4, Number), (5, Meta), (6, Meta), (7, Text)],
    },
    Language {
        extensions: "toml",
        lexer: "toml",
        keywords: "false true",
        styles: &[
            (1, Comment),
            (3, Keyword),
            (4, Number),
            (5, Keyword),
            (6, Name),
            (9, Text),
            (10, Text),
            (11, Text),
            (12, Text),
            (13, Text),
            (14, Number),
            (15, Text),
        ],
    },
    Language {
        extensions: "properties ini cfg conf env editorconfig reg",
        lexer: "props",
        keywords: "",
        styles: &[(1, Comment), (2, Keyword), (4, Meta), (5, Name)],
    },
    Language {
        extensions: "sql",
        lexer: "sql",
        keywords: "add all alter and as asc auto_increment begin between bigint boolean by cascade case char check \
                   collate column commit constraint create cross database date datetime decimal default delete desc \
                   distinct drop else end engine exists false foreign from full function grant group having if in \
                   index inner insert int integer into is join key left like limit longtext not null on or order \
                   outer primary procedure references replace revoke right rollback select set table text then \
                   timestamp tinyint trigger true truncate union unique unsigned update using values varchar view \
                   when where with",
        styles: &[
            (1, Comment),
            (2, Comment),
            (3, Comment),
            (4, Number),
            (5, Keyword),
            (6, Text),
            (7, Text),
            (15, Comment),
            (17, Comment),
            (23, Name),
        ],
    },
    Language {
        extensions: "sh bash zsh",
        lexer: "bash",
        keywords: "break case continue do done echo elif else esac exit export fi for function if in local read \
                   return set shift source then trap unset until while",
        styles: &[
            (2, Comment),
            (3, Number),
            (4, Keyword),
            (5, Text),
            (6, Text),
            (9, Name),
            (10, Name),
            (11, Text),
            (12, Text),
            (13, Text),
        ],
    },
    Language {
        extensions: "ps1 psm1 psd1",
        lexer: "powershell",
        keywords: "begin break catch class continue data do dynamicparam else elseif end enum exit filter finally for \
                   foreach from function if in param process return switch throw trap try until using while",
        styles: &[
            (1, Comment),
            (2, Text),
            (3, Text),
            (4, Number),
            (5, Name),
            (8, Keyword),
            (13, Comment),
            (14, Text),
            (15, Text),
            (16, Comment),
        ],
    },
    Language {
        extensions: "bat cmd",
        lexer: "batch",
        keywords: "call cd copy del do echo else endlocal errorlevel exist exit for goto if in md mkdir move not \
                   pause popd pushd rd rem ren rmdir set setlocal shift start title type",
        styles: &[(1, Comment), (2, Keyword), (3, Meta), (4, Meta), (6, Name), (8, Comment)],
    },
    Language {
        extensions: "md markdown",
        lexer: "markdown",
        keywords: "",
        styles: &[
            (6, Keyword),
            (7, Keyword),
            (8, Keyword),
            (9, Keyword),
            (10, Keyword),
            (11, Keyword),
            (13, Meta),
            (14, Meta),
            (15, Comment),
            (18, Number),
            (19, Text),
            (20, Text),
            (21, Text),
        ],
    },
    Language {
        extensions: "diff patch",
        lexer: "diff",
        keywords: "",
        styles: &[(1, Comment), (2, Keyword), (3, Meta), (4, Number), (5, Name), (6, Text)],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_language_from_the_name() {
        assert_eq!(language("src/A.java").unwrap().lexer, "cpp");
        assert_eq!(language("X.PY").unwrap().lexer, "python");
        assert_eq!(language("Cargo.toml").unwrap().lexer, "toml");
        assert_eq!(language("a.b/.env").unwrap().lexer, "props");
        assert!(language("notes.txt").is_none());
        assert!(language("folder.java/README").is_none());
    }

    #[test]
    fn covers_the_planned_file_types() {
        for extension in
            "java kt c cpp h cs js ts go rs py xml html css json yaml toml properties ini sql sh ps1 bat md diff"
                .split(' ')
        {
            assert!(language(&format!("x.{extension}")).is_some(), "{extension}");
        }
    }

    #[test]
    fn all_syntax_rules_exist() {
        for language in LANGUAGES {
            assert!(crate::editor::has_lexer(language.lexer), "{}", language.lexer);
        }
    }
}
