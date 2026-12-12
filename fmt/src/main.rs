use std::{
    fs,
    io::IsTerminal,
    path::{Path, PathBuf},
    process::ExitCode,
};

use clap::{Parser, ValueEnum};
use colored::Colorize;
use difflib::sequencematcher::SequenceMatcher;

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Emit {
    Files,
    Stdout,
}

#[derive(Parser)]
#[command(name = "zeen-fmt", version, about = "Format Zeen source files")]
struct Args {
    #[arg(
        long,
        help = "Report files that need formatting instead of writing them"
    )]
    check: bool,

    #[arg(long, value_enum, help = "Emit formatted files or stdout")]
    emit: Option<Emit>,

    #[arg(long, help = "Disable colored diff output")]
    no_color: bool,

    #[arg(value_name = "PATH", required = true)]
    paths: Vec<PathBuf>,
}

fn main() -> ExitCode {
    let args = Args::parse();

    if args.check && args.emit.is_some() {
        eprintln!("zeen-fmt: invalid to use `--emit` with `--check`");
        return ExitCode::FAILURE;
    }

    let emit = args.emit.unwrap_or(Emit::Files);
    let color = !args.no_color && std::io::stdout().is_terminal();
    colored::control::set_override(color);
    let mut files = Vec::new();

    for path in &args.paths {
        collect(path, &mut files);
    }

    files.sort();

    let mut unformatted = 0;
    let mut failed = false;

    for file in files {
        let source = match fs::read_to_string(&file) {
            Ok(source) => source,
            Err(error) => {
                eprintln!("zeen-fmt: {}: {}", file.display(), error);
                failed = true;
                continue;
            }
        };

        let formatted = match zeen_fmt::format_source(&source) {
            Ok(formatted) => formatted,
            Err(error) => {
                eprintln!("zeen-fmt: {}: {}", file.display(), error);

                for message in error.errors() {
                    eprintln!("  {message}");
                }

                failed = true;
                continue;
            }
        };

        if emit == Emit::Stdout {
            print!("{}:\n\n{formatted}", file.display());
            continue;
        }

        if formatted == source {
            continue;
        }

        if args.check {
            print_diff(&file, &source, &formatted);
            unformatted += 1;
            continue;
        }

        if let Err(error) = fs::write(&file, formatted) {
            eprintln!("zeen-fmt: {}: {}", file.display(), error);
            failed = true;
        }
    }

    if failed {
        ExitCode::from(2)
    } else if unformatted > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn print_diff(path: &Path, source: &str, formatted: &str) {
    let old: Vec<&str> = source.split('\n').collect();
    let new: Vec<&str> = formatted.split('\n').collect();
    let mut matcher = SequenceMatcher::new(&old, &new);

    for group in matcher.get_grouped_opcodes(3) {
        let line = group.first().map_or(0, |opcode| opcode.first_start) + 1;
        println!("Diff in {}:{}:", path.display(), line);

        for opcode in group {
            let (old_prefix, new_prefix) = match opcode.tag.as_str() {
                "equal" => (" ", ""),
                "delete" => ("-", ""),
                "insert" => ("", "+"),
                _ => ("-", "+"),
            };

            if !old_prefix.is_empty() {
                for line in &old[opcode.first_start..opcode.first_end] {
                    println!("{}", format_line(old_prefix, line));
                }
            }

            if !new_prefix.is_empty() {
                for line in &new[opcode.second_start..opcode.second_end] {
                    println!("{}", format_line(new_prefix, line));
                }
            }
        }
    }
}

fn format_line(prefix: &str, line: &str) -> String {
    let text = format!("{prefix}{line}");
    match prefix {
        "-" => text.red().to_string(),
        "+" => text.green().to_string(),
        _ => text,
    }
}

fn collect(path: &Path, files: &mut Vec<PathBuf>) {
    if path.is_dir() {
        let entries = match fs::read_dir(path) {
            Ok(entries) => entries,
            Err(error) => {
                eprintln!("zeen-fmt: {}: {}", path.display(), error);
                return;
            }
        };

        for entry in entries.flatten() {
            collect(&entry.path(), files);
        }

        return;
    }

    if path.extension().is_some_and(|extension| extension == "zn") {
        files.push(path.to_path_buf());
    }
}

#[cfg(test)]
mod tests {
    use super::format_line;

    #[test]
    fn colors_removed_and_added_lines() {
        colored::control::set_override(true);
        assert_eq!(format_line("-", "old"), "\x1b[31m-old\x1b[0m");
        assert_eq!(format_line("+", "new"), "\x1b[32m+new\x1b[0m");
        assert_eq!(format_line(" ", "same"), " same");

        colored::control::set_override(false);
        assert_eq!(format_line("-", "old"), "-old");
        assert_eq!(format_line("+", "new"), "+new");
    }
}
