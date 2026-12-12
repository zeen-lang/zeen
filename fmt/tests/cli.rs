use std::{fs, path::PathBuf, process::Command};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("zeen-fmt-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir).expect("temp dir should be created");
    dir
}

#[test]
fn check_reports_and_write_formats() {
    let dir = temp_dir("check");
    let file = dir.join("sample.zn");
    fs::write(&file, "fn main() {\n    let x = 1;\n}\n").expect("sample should be written");

    let output = Command::new(env!("CARGO_BIN_EXE_zeen-fmt"))
        .arg("--check")
        .arg("--no-color")
        .arg(&dir)
        .output()
        .expect("binary should run");

    assert_eq!(output.status.code(), Some(1));

    let stdout = String::from_utf8(output.stdout).expect("stdout should be utf-8");

    assert_eq!(
        stdout,
        format!(
            "Diff in {}:1:\n fn main() {{\n-    let x = 1;\n+  let x = 1;\n }}\n \n",
            file.display()
        )
    );
    assert_eq!(
        fs::read_to_string(&file).expect("sample should be readable"),
        "fn main() {\n    let x = 1;\n}\n"
    );

    let status = Command::new(env!("CARGO_BIN_EXE_zeen-fmt"))
        .arg(&dir)
        .status()
        .expect("binary should run");

    assert_eq!(status.code(), Some(0));
    assert_eq!(
        fs::read_to_string(&file).expect("sample should be readable"),
        "fn main() {\n  let x = 1;\n}\n"
    );

    let output = Command::new(env!("CARGO_BIN_EXE_zeen-fmt"))
        .arg("--check")
        .arg(&dir)
        .output()
        .expect("binary should run");

    assert_eq!(output.status.code(), Some(0));
    assert!(output.stdout.is_empty());

    fs::remove_dir_all(&dir).expect("temp dir should be removed");
}

#[test]
fn skips_files_with_other_extensions() {
    let dir = temp_dir("skip");
    let file = dir.join("notes.txt");
    fs::write(&file, "not zeen\n").expect("file should be written");

    let status = Command::new(env!("CARGO_BIN_EXE_zeen-fmt"))
        .arg("--check")
        .arg(&dir)
        .status()
        .expect("binary should run");

    assert_eq!(status.code(), Some(0));
    assert_eq!(
        fs::read_to_string(&file).expect("file should be readable"),
        "not zeen\n"
    );

    fs::remove_dir_all(&dir).expect("temp dir should be removed");
}

#[test]
fn emits_stdout_without_writing() {
    let dir = temp_dir("stdout");
    let file = dir.join("sample.zn");
    let source = "fn main() {\n    let x = 1;\n}\n";
    fs::write(&file, source).expect("sample should be written");

    let output = Command::new(env!("CARGO_BIN_EXE_zeen-fmt"))
        .arg("--emit=stdout")
        .arg(&file)
        .output()
        .expect("binary should run");

    assert_eq!(output.status.code(), Some(0));

    let stdout = String::from_utf8(output.stdout).expect("stdout should be utf-8");

    assert_eq!(
        stdout,
        format!("{}:\n\nfn main() {{\n  let x = 1;\n}}\n", file.display())
    );
    assert_eq!(
        fs::read_to_string(&file).expect("sample should be readable"),
        source
    );

    fs::remove_dir_all(&dir).expect("temp dir should be removed");
}

#[test]
fn rejects_emit_with_check() {
    let dir = temp_dir("emit-check");
    let file = dir.join("sample.zn");
    fs::write(&file, "fn main() {}\n").expect("sample should be written");

    let output = Command::new(env!("CARGO_BIN_EXE_zeen-fmt"))
        .arg("--check")
        .arg("--emit=stdout")
        .arg(&file)
        .output()
        .expect("binary should run");

    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8(output.stderr)
            .expect("stderr should be utf-8")
            .contains("invalid to use `--emit` with `--check`")
    );

    fs::remove_dir_all(&dir).expect("temp dir should be removed");
}
