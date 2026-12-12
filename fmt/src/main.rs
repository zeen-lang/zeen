use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

use clap::{Parser, ValueEnum};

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
            println!("needs formatting: {}", file.display());
            unformatted += 1;
            continue;
        }

        if let Err(error) = fs::write(&file, formatted) {
            eprintln!("zeen-fmt: {}: {}", file.display(), error);
            failed = true;
        }
    }

    if args.check && unformatted > 0 {
        if unformatted == 1 {
            println!("1 file needs formatting");
        } else {
            println!("{unformatted} files need formatting");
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
