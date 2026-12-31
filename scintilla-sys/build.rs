use std::{env, fs, path::Path, path::PathBuf};

fn sources(folder: &str) -> impl Iterator<Item = PathBuf> {
    let files = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    // ScintillaDLL.cxx is only for a separate DLL.
    files.filter(|path| path.extension().is_some_and(|e| e == "cxx") && !path.ends_with("ScintillaDLL.cxx"))
}

fn compiler() -> cc::Build {
    let mut build = cc::Build::new();
    build.cpp(true).std("c++17").flag("-utf-8").flag("-EHsc").opt_level(2).warnings(false);
    build.define("NDEBUG", None).define("UNICODE", None).define("_UNICODE", None).include("scintilla/include");
    build
}

fn main() {
    for folder in ["build.rs", "scintilla", "lexilla"] {
        println!("cargo:rerun-if-changed={folder}");
    }
    compiler()
        .include("scintilla/src")
        .files(sources("scintilla/src"))
        .files(sources("scintilla/win32"))
        .compile("scintilla");
    compiler()
        .include("lexilla/include")
        .include("lexilla/lexlib")
        .files(sources("lexilla/lexlib"))
        .files(sources("lexilla/lexers"))
        .file("lexilla/src/Lexilla.cxx")
        .compile("lexilla");
    for library in ["user32", "gdi32", "imm32", "ole32", "oleaut32", "advapi32"] {
        println!("cargo:rustc-link-lib={library}");
    }

    // Take the message numbers from the header, so that no number is typed by hand.
    let header = fs::read_to_string("scintilla/include/Scintilla.h").unwrap();
    let mut constants = String::new();
    for line in header.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if let ["#define", name, value] = words[..]
            && ["SCI_", "SCN_", "SC_", "STYLE_", "ANNOTATION_", "INDIC_"].iter().any(|prefix| name.starts_with(prefix))
            && let Ok(value) =
                value.strip_prefix("0x").map_or_else(|| value.parse(), |hex| u32::from_str_radix(hex, 16))
        {
            constants += &format!("pub const {name}: u32 = {value};\n");
        }
    }
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("constants.rs"), constants).unwrap();
}
