//! Exercise the installed binary, including clap's early help/error exits.
use std::{
    fs,
    path::Path,
    process::{Command, Output, Stdio},
};

fn cli() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_prism-cli"));
    cmd.env("LC_ALL", "C")
        .env_remove("PRISM_LANG")
        .stdin(Stdio::null());
    cmd
}

fn stdout(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn catalog_text<'a>(catalog: &'a str, key: &str) -> &'a str {
    catalog
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .find_map(|(name, value)| (name == key).then_some(value))
        .unwrap()
}

#[test]
fn every_release_language_has_a_catalog_and_user_guide() {
    let required = "ar bg bn ca cs da de el en es et fi fr ga he hi hr id is it ja ko lb lt lv mi ms mt nb nl nn pt rm sk sl sv ta tr ur zh-Hans zh-Hant"
        .split_whitespace().collect::<std::collections::BTreeSet<_>>();
    let package = Path::new(env!("CARGO_MANIFEST_DIR"));
    let catalogs = fs::read_dir(package.join("locales"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("txt"))
        .map(|p| p.file_stem().unwrap().to_str().unwrap().to_owned())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        catalogs
            .iter()
            .map(String::as_str)
            .collect::<std::collections::BTreeSet<_>>(),
        required
    );
    for code in required {
        assert!(
            package.join(format!("../../docs/i18n/{code}.md")).is_file(),
            "missing {code} user guide"
        );
    }
}

#[test]
fn every_embedded_language_serves_all_command_help_and_diagnostics() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
    for file in fs::read_dir(root).unwrap() {
        let file = file.unwrap().path();
        if file.extension().and_then(|s| s.to_str()) != Some("txt") {
            continue;
        }
        let code = file.file_stem().unwrap().to_str().unwrap();
        let catalog = fs::read_to_string(&file).unwrap();
        for name in ["app", "datagen", "scan", "query"] {
            let mut cmd = cli();
            if name != "app" {
                cmd.arg("help").arg(name);
            } else {
                cmd.arg("--help");
            }
            let text = stdout(cmd.args(["--lang", code]).output().unwrap());
            assert!(
                text.contains(catalog_text(&catalog, name)),
                "{code}/{name}: {text}"
            );
            assert!(text.contains("--lang") && text.contains("--help"), "{text}");
        }
        let output = cli()
            .args(["--lang", code, "scan", "--unknown"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        let err = String::from_utf8(output.stderr).unwrap();
        assert!(
            err.contains(catalog_text(&catalog, "error")) && err.contains("--unknown"),
            "{code}: {err}"
        );
    }
}

#[test]
fn locale_priority_handles_posix_aliases_and_unknown_languages() {
    let conventional = stdout(
        cli()
            .env("LC_ALL", "zh_TW.UTF-8")
            .arg("--help")
            .output()
            .unwrap(),
    );
    let explicit = stdout(cli().args(["--lang=zh-Hant", "--help"]).output().unwrap());
    assert_eq!(conventional, explicit);
    let env = stdout(
        cli()
            .env("PRISM_LANG", "fr_CA.UTF-8")
            .arg("--help")
            .output()
            .unwrap(),
    );
    let explicit = stdout(cli().args(["--lang", "fr", "--help"]).output().unwrap());
    assert_eq!(env, explicit);
    let german = stdout(
        cli()
            .env("PRISM_LANG", "fr")
            .args(["--help", "--lang=de"])
            .output()
            .unwrap(),
    );
    assert_ne!(german, env);
    assert_eq!(
        german,
        stdout(cli().args(["--lang=de", "--help"]).output().unwrap())
    );
    assert_eq!(
        stdout(cli().env("LC_ALL", "zz_ZZ").arg("--help").output().unwrap()),
        stdout(cli().args(["--lang=en", "--help"]).output().unwrap())
    );
    let version = stdout(cli().args(["--lang", "fr", "--version"]).output().unwrap());
    assert_eq!(
        version.trim(),
        concat!("prism-cli ", env!("CARGO_PKG_VERSION"))
    );
    let malformed = cli()
        .args(["scan", "--threads", "--lang", "fr", "2"])
        .output()
        .unwrap();
    assert_eq!(malformed.status.code(), Some(2));
    let positional = cli()
        .args(["query", "--lang", "fr", "--", "--lang=de"])
        .output()
        .unwrap();
    assert_eq!(positional.status.code(), Some(1));
    let french = include_str!("../locales/fr.txt");
    assert!(String::from_utf8(positional.stderr).unwrap().contains(
        catalog_text(french, "query_error")
            .split('{')
            .next()
            .unwrap()
    ));
    let invalid = cli().args(["--lang", "zz", "--help"]).output().unwrap();
    assert_eq!(invalid.status.code(), Some(2));
    assert!(invalid.stdout.is_empty());
    assert!(String::from_utf8(invalid.stderr).unwrap().contains("zz"));
}

#[test]
fn localized_runtime_keeps_json_and_selected_bytes_language_independent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data");
    fs::write(&path, b"{\"n\":1}\n{\"n\":2}").unwrap();
    let lang = "de";
    let output = cli()
        .args([
            "scan",
            "--stats",
            "--lang",
            lang,
            "--engine",
            "scalar",
            "--json",
            "--verify-oracle",
        ])
        .arg(&path)
        .output()
        .unwrap();
    let report = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.success());
    for field in [
        r#""oracle_verified":true"#,
        r#""records":2"#,
        r#""selection_reason":"explicit scalar request""#,
    ] {
        assert!(report.contains(field), "{report}");
    }
    let catalog = include_str!("../locales/de.txt");
    let err = String::from_utf8(output.stderr).unwrap();
    assert!(
        err.contains(catalog_text(catalog, "panel"))
            && err.contains(catalog_text(catalog, "route_scalar"))
    );
    let output = cli()
        .args(["query", ".n == 2", "--lang", lang, "--stats"])
        .arg(path)
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"{\"n\":2}");
    let missing = dir.path().join("absent dataset");
    let err = cli()
        .args(["scan", "--lang", lang])
        .arg(&missing)
        .output()
        .unwrap();
    assert_eq!(err.status.code(), Some(1));
    let err = String::from_utf8(err.stderr).unwrap();
    assert!(err.contains("absent dataset") && err.contains(catalog_text(catalog, "file_missing")));
    let failure = cli()
        .args(["query", ".n = 2", "--lang", lang])
        .output()
        .unwrap();
    assert_eq!(failure.status.code(), Some(1));
    assert!(failure.stdout.is_empty());
    assert!(String::from_utf8(failure.stderr)
        .unwrap()
        .contains(catalog_text(catalog, "query_op")));
}

#[test]
fn both_installed_names_show_their_own_version_and_help() {
    for (name, bin) in [
        ("prism", env!("CARGO_BIN_EXE_prism")),
        ("prism-cli", env!("CARGO_BIN_EXE_prism-cli")),
    ] {
        let version = stdout(Command::new(bin).arg("--version").output().unwrap());
        assert_eq!(
            version.trim(),
            format!("{name} {}", env!("CARGO_PKG_VERSION"))
        );
        let help = stdout(
            Command::new(bin)
                .args(["--lang", "en", "query", "--help"])
                .output()
                .unwrap(),
        );
        assert!(help.contains(&format!("Usage: {name} query")), "{help}");
        assert!(help.contains("--limit"));
    }
}
