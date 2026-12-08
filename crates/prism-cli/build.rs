//! Compile the UTF-8 catalogs into the binary, including checks for missing
//! messages and translated placeholders. The executable needs no locale files.
use std::collections::BTreeMap;
use std::env;
use std::fmt::Write;
use std::fs;
use std::path::Path;

fn read(path: &Path) -> BTreeMap<String, String> {
    let mut messages = BTreeMap::new();
    for (n, line) in fs::read_to_string(path).unwrap().lines().enumerate() {
        let (key, text) = line
            .split_once('\t')
            .unwrap_or_else(|| panic!("{}:{}: expected key and text", path.display(), n + 1));
        assert!(
            !key.is_empty() && !text.trim().is_empty() && !text.contains('\t'),
            "{}:{key}",
            path.display()
        );
        assert!(
            messages.insert(key.to_owned(), text.to_owned()).is_none(),
            "{}: duplicate {key}",
            path.display()
        );
    }
    messages
}

fn placeholders(text: &str) -> Vec<&str> {
    let mut result = Vec::new();
    for part in text.split('{').skip(1) {
        let (name, _) = part.split_once('}').expect("unterminated placeholder");
        result.push(name);
    }
    result.sort_unstable();
    result
}

fn main() {
    println!("cargo:rerun-if-changed=locales");
    let english = read(Path::new("locales/en.txt"));
    let mut catalogs = BTreeMap::new();
    for entry in fs::read_dir("locales").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|v| v.to_str()) != Some("txt") {
            continue;
        }
        let code = path.file_stem().unwrap().to_str().unwrap().to_owned();
        let messages = read(&path);
        assert!(
            messages.keys().eq(english.keys()),
            "incomplete catalog {code}"
        );
        for (key, text) in &messages {
            assert_eq!(
                placeholders(text),
                placeholders(&english[key]),
                "{code}:{key}"
            );
        }
        catalogs.insert(code, messages);
    }
    let mut out = format!(
        "const KEYS: &[&str] = &{:?};\n",
        english.keys().collect::<Vec<_>>()
    );
    out.push_str("const CATALOGS: &[(&str, &[&str])] = &[\n");
    for (code, messages) in &catalogs {
        writeln!(
            out,
            "({code:?}, &{:?}),",
            messages.values().collect::<Vec<_>>()
        )
        .unwrap();
    }
    out.push_str("];\n");
    fs::write(
        Path::new(&env::var_os("OUT_DIR").unwrap()).join("catalogs.rs"),
        out,
    )
    .unwrap();
}
