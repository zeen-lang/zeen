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
        .arg(&dir)
        .output()
        .expect("binary should run");

    assert_eq!(output.status.code(), Some(1));

    let stdout = String::from_utf8(output.stdout).expect("stdout should be utf-8");

    assert!(stdout.contains(&format!("needs formatting: {}", file.display())));
    assert!(stdout.contains("1 file needs formatting"));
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
