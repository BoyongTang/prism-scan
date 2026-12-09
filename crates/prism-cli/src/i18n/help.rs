//! Clap owns the grammar and supplies option names, value choices and defaults.
//! Descriptions and section headings come from the selected language catalog.
use super::{Cli, Locale, CATALOGS};
use clap::{Arg, CommandFactory, Error};
use std::io::{self, Write};

pub(super) fn languages(locale: Locale, out: &mut impl Write) -> io::Result<()> {
    let codes = CATALOGS.iter().map(|(tag, _)| *tag).collect::<Vec<_>>();
    writeln!(out, "{}: {}", locale.text("languages"), codes.join(", "))
}

fn argument(locale: Locale, arg: &Arg, out: &mut impl Write) -> io::Result<()> {
    let id = arg.get_id().as_str();
    let key = match id {
        "gpu_threshold_mb" => "gpu_threshold",
        "query" => "query_expr",
        "subcommand" => "help_command",
        _ => id,
    };
    let mut names = Vec::new();
    if let Some(c) = arg.get_short() {
        names.push(format!("-{c}"));
    }
    if let Some(s) = arg.get_long() {
        names.push(format!("--{s}"));
    }
    let mut syntax = names.join(", ");
    if arg.get_action().takes_values() {
        if !syntax.is_empty() {
            syntax.push(' ');
        }
        let value = id.to_ascii_uppercase();
        if arg.is_positional() && !arg.is_required_set() {
            syntax.push_str(&format!("[{value}]"));
        } else {
            syntax.push_str(&format!("<{value}>"));
        }
    }
    if arg.get_num_args().is_some_and(|n| n.max_values() > 1) {
        syntax.push_str("...");
    }
    let mut details = String::new();
    if arg.get_action().takes_values() {
        if let Some(default) = arg.get_default_values().first() {
            details.push_str(&format!(
                " [{}: {}]",
                locale.text("default"),
                default.to_string_lossy()
            ));
        }
        if let Some(values) = arg.get_value_parser().possible_values() {
            let values = values.map(|v| v.get_name().to_owned()).collect::<Vec<_>>();
            details.push_str(&format!(
                " [{}: {}]",
                locale.text("values"),
                values.join(", ")
            ));
        }
    }
    writeln!(out, "  {syntax:26} {}{details}", locale.text(key))
}

pub(super) fn print(locale: Locale, err: &Error, out: &mut impl Write) -> io::Result<()> {
    let mut root = Cli::command();
    root.build();
    // Help for 'help scan' and 'scan --help' has the same clap usage target.
    let original = err.to_string();
    let usage = original
        .lines()
        .find_map(|line| line.strip_prefix("Usage: "))
        .unwrap_or("prism");
    let subname = usage.split_whitespace().nth(1);
    let cmd = subname
        .and_then(|s| root.find_subcommand(s))
        .unwrap_or(&root);
    let key = match cmd.get_name() {
        "help" => "help_command",
        "prism-cli" | "prism" => "app",
        name => name,
    };
    let localized_usage = if locale.english() {
        usage.to_owned()
    } else {
        usage
            .replace(
                "[COMMAND]",
                &format!("[{}]", locale.text("commands").to_uppercase()),
            )
            .replace(
                "[OPTIONS]",
                &format!("[{}]", locale.text("options").to_uppercase()),
            )
            .replace(
                "<COMMAND>",
                &format!("<{}>", locale.text("commands").to_uppercase()),
            )
    };
    writeln!(
        out,
        "{}\n\n{}: {localized_usage}",
        locale.text(key),
        locale.text("usage")
    )?;
    if cmd.has_subcommands() && cmd.get_name() != "help" {
        writeln!(out, "\n{}:", locale.text("commands"))?;
        for sub in cmd.get_subcommands() {
            let name = sub.get_name();
            let key = if name == "help" { "help_command" } else { name };
            writeln!(out, "  {name:26} {}", locale.text(key))?;
        }
    }
    for (positional, heading) in [(true, "arguments"), (false, "options")] {
        let args = cmd
            .get_arguments()
            .filter(|a| a.is_positional() == positional && !a.is_hide_set());
        let mut first = true;
        for arg in args {
            if first {
                writeln!(out, "\n{}:", locale.text(heading))?;
                first = false;
            }
            argument(locale, arg, out)?;
        }
    }
    writeln!(out)?;
    languages(locale, out)
}
