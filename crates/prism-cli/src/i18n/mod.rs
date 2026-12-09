//! Language selection is settled once, before clap handles help or parse errors.
mod errors;
mod help;

use super::Cli;
use clap::{error::ErrorKind, CommandFactory, FromArgMatches};
use std::{
    env,
    ffi::OsString,
    io::{self, Write},
    process::ExitCode,
    sync::OnceLock,
};

include!(concat!(env!("OUT_DIR"), "/catalogs.rs"));

#[derive(Clone, Copy)]
pub(super) struct Locale {
    pub code: &'static str,
    messages: &'static [&'static str],
}

static SELECTED: OnceLock<Locale> = OnceLock::new();

fn catalog(code: &str) -> Option<Locale> {
    CATALOGS
        .iter()
        .find(|(tag, _)| tag.eq_ignore_ascii_case(code))
        .map(|&(code, messages)| Locale { code, messages })
}

fn lookup(name: &str) -> Option<Locale> {
    let normalized = name
        .split(['.', '@'])
        .next()?
        .replace('_', "-")
        .to_ascii_lowercase();
    if let Some(locale) = catalog(&normalized) {
        return Some(locale);
    }
    let mut parts = normalized.split('-');
    let base = parts.next()?;
    let tag = match base {
        "c" | "posix" => "en",
        "no" => "nb",
        "zh" => {
            let subtags = parts.collect::<Vec<_>>();
            if subtags.contains(&"hant")
                || (!subtags.contains(&"hans")
                    && subtags.iter().any(|s| matches!(*s, "tw" | "hk" | "mo")))
            {
                "zh-Hant"
            } else {
                "zh-Hans"
            }
        }
        _ => base,
    };
    catalog(tag)
}

pub(super) fn current() -> Locale {
    SELECTED
        .get()
        .copied()
        .unwrap_or_else(|| catalog("en").expect("built-in English"))
}

impl Locale {
    pub fn text(self, key: &str) -> &'static str {
        self.messages[KEYS
            .binary_search(&key)
            .unwrap_or_else(|_| panic!("unknown message key {key}"))]
    }

    pub fn format(self, key: &str, args: &[(&str, &str)]) -> String {
        let mut text = self.text(key);
        let mut result = String::with_capacity(text.len());
        while let Some((prefix, placeholder)) = text.split_once('{') {
            let (name, rest) = placeholder.split_once('}').expect("checked catalog");
            result.push_str(prefix);
            result.push_str(
                args.iter()
                    .find(|(k, _)| *k == name)
                    .expect("message argument")
                    .1,
            );
            text = rest;
        }
        result.push_str(text);
        result
    }

    pub fn english(self) -> bool {
        self.code == "en"
    }

    pub fn field(self, key: &'static str) -> &'static str {
        if self.english() {
            return key;
        }
        match key {
            "GB/s" | "GiB/s" | "M_records/s" => key,
            "input_bytes" => self.text("file_bytes"),
            "engine" => self.text("field_engine"),
            "threads" => self.text("field_threads"),
            "repeat" => self.text("field_repeat"),
            "batch_mb" => self.text("field_batch"),
            "input_records" => self.text("records"),
            _ => self.text(key),
        }
    }

    pub fn value(self, raw: &str) -> &str {
        if self.english() {
            return raw;
        }
        match raw {
            "true" => self.text("yes"),
            "false" => self.text("no"),
            "null" | "N/A" => self.text("na"),
            _ => raw,
        }
    }

    pub fn reason(self, raw: &'static str) -> std::borrow::Cow<'static, str> {
        if self.english() {
            return raw.into();
        }
        let (key, parameters) = match raw {
            "explicit scalar request" => ("route_scalar", ""),
            "explicit SIMD request" => ("route_simd", ""),
            "explicit Metal request" => ("route_metal", ""),
            "explicit wgpu/WGSL request" => ("route_wgpu", ""),
            "input below explicit GPU threshold" => ("route_small", "--gpu-threshold-mb"),
            "input below default 64 MiB GPU threshold" => ("route_small", "64 MiB"),
            "multicore Apple Silicon: SIMD through 4 GiB" => {
                ("route_small", "Apple Silicon, ≤4 GiB")
            }
            "explicit GPU threshold reached with unified-memory Metal" => {
                ("route_large", "--gpu-threshold-mb, Metal")
            }
            "default 64 MiB threshold reached with unified-memory Metal" => {
                ("route_large", "64 MiB, Metal")
            }
            "above multicore Apple Silicon SIMD range with unified-memory Metal" => {
                ("route_large", "Apple Silicon, >4 GiB, Metal")
            }
            "GPU threshold reached with hardware Vulkan" => ("route_large", "Vulkan"),
            "no suitable unified-memory Metal device" => ("route_cpu", "Metal"),
            "no suitable hardware Vulkan adapter" => ("route_cpu", "Vulkan"),
            "stdin stream with CPU workers" => ("route_stdin", ""),
            "compressed stream with CPU workers" => ("route_stream", ""),
            "input stream with CPU workers" => return "FIFO → CPU".into(),
            "multiple inputs with per-source backend selection" => ("route_multi", ""),
            other => return other.into(),
        };
        if parameters.is_empty() {
            self.text(key).into()
        } else {
            format!("{} ({parameters})", self.text(key)).into()
        }
    }
}

fn from_environment() -> Locale {
    // POSIX chooses one effective message locale, including C/POSIX.
    ["PRISM_LANG", "LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|key| env::var(key).ok().filter(|value| !value.is_empty()))
        .and_then(|name| lookup(&name))
        .unwrap_or_else(|| catalog("en").unwrap())
}

/// Move global language switches ahead of clap's built-in `help` command,
/// which otherwise treats every trailing token as a nested command name.
/// Do not inspect positional values beyond the option terminator.
fn prepare_arguments(args: Vec<OsString>) -> (Vec<OsString>, Option<String>) {
    let mut options = Vec::new();
    let mut requested = None;
    let mut command = None;
    let mut i = 1;
    while let Some(arg) = args.get(i) {
        if arg == "--" {
            break;
        }
        if let Some(value) = arg.to_str().and_then(|s| s.strip_prefix("--lang=")) {
            options.push(i);
            requested = Some(value.to_owned());
        } else if arg == "--lang" {
            if let Some(value) = args
                .get(i + 1)
                .and_then(|a| a.to_str())
                .filter(|s| !s.starts_with('-'))
            {
                options.extend([i, i + 1]);
                requested = Some(value.to_owned());
                i += 1;
            }
        } else if command.is_none() {
            command = Some(arg);
        }
        i += 1;
    }
    if !command.is_some_and(|c| c == "help") || options.is_empty() {
        return (args, requested);
    }
    let mut leading = Vec::new();
    let mut rest = Vec::new();
    for (i, arg) in args.into_iter().enumerate() {
        if i == 0 || options.binary_search(&i).is_ok() {
            leading.push(arg);
        } else {
            rest.push(arg);
        }
    }
    leading.extend(rest);
    (leading, requested)
}

pub(super) enum Parsed {
    Invoke(Cli),
    Exit(ExitCode),
}

pub(super) fn parse(name: &'static str) -> io::Result<Parsed> {
    let (args, requested) = prepare_arguments(env::args_os().collect());
    let fallback = from_environment();
    let locale = if let Some(code) = requested.as_deref() {
        if let Some(language) = lookup(code) {
            language
        } else {
            let mut err = io::stderr().lock();
            writeln!(
                err,
                "{}: {}",
                fallback.text("error"),
                fallback.format("bad_lang", &[("value", code)])
            )?;
            help::languages(fallback, &mut err)?;
            return Ok(Parsed::Exit(ExitCode::from(2)));
        }
    } else {
        fallback
    };
    let _ = SELECTED.set(locale);
    let command = Cli::command().name(name).bin_name(name);
    match command
        .try_get_matches_from(args)
        .and_then(|m| Cli::from_arg_matches(&m))
    {
        Ok(cli) => Ok(Parsed::Invoke(cli)),
        Err(err) => {
            let status = ExitCode::from(err.exit_code() as u8);
            match err.kind() {
                ErrorKind::DisplayVersion => write!(io::stdout().lock(), "{err}")?,
                ErrorKind::DisplayHelp => help::print(locale, &err, &mut io::stdout().lock())?,
                ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
                    help::print(locale, &err, &mut io::stderr().lock())?
                }
                _ => errors::argument(locale, &err, &mut io::stderr().lock())?,
            }
            Ok(Parsed::Exit(status))
        }
    }
}
pub(super) use errors::{operational, FileError};
