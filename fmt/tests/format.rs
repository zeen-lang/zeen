use std::{
    fs,
    path::{Path, PathBuf},
};

use zeen_fmt::format_source;

fn check(source: &str, expected: &str) {
    let formatted = format_source(source).expect("source should parse");
    assert_eq!(formatted, expected);

    let again = format_source(&formatted).expect("formatted output should parse");
    assert_eq!(again, formatted, "formatting is not idempotent");
}

#[test]
fn sorts_use_runs_and_keeps_their_groups() {
    check(
        "use std.zeta;\nuse std.alpha;\nuse std.beta;\n\nuse std.other;\n\nfn main() {}\n",
        "use std.alpha;\nuse std.beta;\nuse std.zeta;\n\nuse std.other;\n\nfn main() {}\n",
    );
}

#[test]
fn keeps_const_address_of() {
    check(
        "fn main() {\n  let p: *const i32 = &const value;\n}\n",
        "fn main() {\n  let p: *const i32 = &const value;\n}\n",
    );
}

#[test]
fn keeps_short_enum_variants() {
    check(
        "fn main() {\n  let a: Status = .active;\n  let b: Status = .code(7);\n  let c: Status = .point { .x = 1 };\n}\n",
        "fn main() {\n  let a: Status = .active;\n  let b: Status = .code(7);\n  let c: Status = .point { .x = 1 };\n}\n",
    );
}

#[test]
fn keeps_user_blank_lines() {
    check(
        "fn a() {}\n\n\n\nfn b() {}\n",
        "fn a() {}\n\n\n\nfn b() {}\n",
    );
}

#[test]
fn adds_no_blank_lines() {
    check(
        "extern fn one() void;\nextern fn two() void;\nfn three() {}\n",
        "extern fn one() void;\nextern fn two() void;\nfn three() {}\n",
    );
}

#[test]
fn keeps_blank_after_conditional_block() {
    check(
        "@os[windows] {}\n\nfn a() {}\n\n@os[windows] {\n  fn b() {}\n} else {\n  fn c() {}\n}\n\nfn d() {}\n",
        "@os[windows] {}\n\nfn a() {}\n\n@os[windows] {\n  fn b() {}\n} else {\n  fn c() {}\n}\n\nfn d() {}\n",
    );
}

#[test]
fn keeps_blank_lines_inside_comment_blocks() {
    check(
        "// one\n// two\n\n// three\n\nfn a() {}\n",
        "// one\n// two\n\n// three\n\nfn a() {}\n",
    );
}

#[test]
fn breaks_long_call() {
    check(
        "fn long() {\n  let value = some_function_call(argument_one, argument_two, argument_three, argument_four, argument_five);\n}\n",
        concat!(
            "fn long() {\n",
            "  let value = some_function_call(\n",
            "    argument_one,\n",
            "    argument_two,\n",
            "    argument_three,\n",
            "    argument_four,\n",
            "    argument_five,\n",
            "  );\n",
            "}\n",
        ),
    );
}

#[test]
fn trailing_comma_forces_multiline() {
    check(
        "fn main() {\n  let a = call(one, two);\n  let b = call(one, two,);\n}\n",
        concat!(
            "fn main() {\n",
            "  let a = call(one, two);\n",
            "  let b = call(\n",
            "    one,\n",
            "    two,\n",
            "  );\n",
            "}\n",
        ),
    );
}

#[test]
fn expands_block_statements() {
    check(
        "fn next() {\n    if (a) { b(); } else { c(); }\n    while (a) { b(); }\n}\n",
        concat!(
            "fn next() {\n",
            "  if (a) {\n",
            "    b();\n",
            "  } else {\n",
            "    c();\n",
            "  }\n",
            "  while (a) {\n",
            "    b();\n",
            "  }\n",
            "}\n",
        ),
    );
}

#[test]
fn keeps_comments() {
    check(
        "// header\nfn main() {\n    // leading\n    let x = 1; // trailing\n    let y = 2;\n}\n",
        "// header\nfn main() {\n  // leading\n  let x = 1;  // trailing\n  let y = 2;\n}\n",
    );
}

#[test]
fn expands_switch_arm_with_statement() {
    check(
        "fn pick(x: i32) i32 {\n    switch (x) {\n        0 => 1,\n        1 => { let y = 2; return y; },\n        _ => 0,\n    }\n}\n",
        concat!(
            "fn pick(x: i32) i32 {\n",
            "  switch (x) {\n",
            "    0 => 1,\n",
            "    1 => {\n",
            "      let y = 2;\n",
            "      return y;\n",
            "    },\n",
            "    _ => 0,\n",
            "  }\n",
            "}\n",
        ),
    );
}

#[test]
fn separates_struct_methods() {
    check(
        "struct S {\n  pub fn one() void {}\n\n  pub fn two() void {}\n}\n",
        "struct S {\n  pub fn one() void {}\n\n  pub fn two() void {}\n}\n",
    );
}

#[test]
fn keeps_field_chain_attached_to_call() {
    check(
        "fn f() {\n  let y = Result.Ok(Metadata { ._len = 1, });\n}\n",
        concat!(
            "fn f() {\n",
            "  let y = Result.Ok(\n",
            "    Metadata {\n",
            "      ._len = 1,\n",
            "    },\n",
            "  );\n",
            "}\n",
        ),
    );
}

#[test]
fn keeps_plain_else_without_directive() {
    check(
        concat!(
            "@os[windows] {\n  use std.b;\n  use std.a;\n} else {\n  use std.d;\n  use std.c;\n}\n\n",
            "fn f() {\n  @os[windows] { a(); } else { b(); }\n  const x = @os[windows] { 1 } else { 2 };\n}\n",
        ),
        concat!(
            "@os[windows] {\n  use std.a;\n  use std.b;\n} else {\n  use std.c;\n  use std.d;\n}\n\n",
            "fn f() {\n  @os[windows] {\n    a();\n  } else {\n    b();\n  }\n",
            "  const x = @os[windows] {\n    1\n  } else {\n    2\n  };\n}\n",
        ),
    );
}

#[test]
fn counts_number_literals_toward_width() {
    check(
        concat!(
            "fn f() {\n  if (a) {\n    if (b) {\n",
            "      if (MoveFileA(@as([*]const c_char, cfrom.as_ptr()), @as([*]const c_char, cto.as_ptr())) == 0) {\n",
            "        return;\n      }\n    }\n  }\n}\n",
        ),
        concat!(
            "fn f() {\n  if (a) {\n    if (b) {\n",
            "      if (\n",
            "        MoveFileA(@as([*]const c_char, cfrom.as_ptr()), @as([*]const c_char, cto.as_ptr())) == 0\n",
            "      ) {\n",
            "        return;\n      }\n    }\n  }\n}\n",
        ),
    );
}

#[test]
fn keeps_interface_on_builtin_implement() {
    check(
        "implement Float : builtin f64 {\n  pub fn abs(*const self) f64 { return 0; }\n}\n",
        concat!(
            "implement Float : builtin f64 {\n",
            "  pub fn abs(*const self) f64 {\n",
            "    return 0;\n",
            "  }\n",
            "}\n",
        ),
    );
}

#[test]
fn breaks_parameters_before_generics() {
    check(
        "fn set_find_in_bucket[T: Hash + Eq](bucket: *List[SetEntry[T]], key: *const T, hash: u64) Option[usize] {\n  return Option.None;\n}\n",
        concat!(
            "fn set_find_in_bucket[T: Hash + Eq](\n",
            "  bucket: *List[SetEntry[T]],\n",
            "  key: *const T,\n",
            "  hash: u64,\n",
            ") Option[usize] {\n",
            "  return Option.None;\n",
            "}\n",
        ),
    );
}

#[test]
fn reports_parse_errors() {
    let error = format_source("fn main( {").expect_err("invalid source should fail");
    assert!(!error.errors().is_empty());
}

#[test]
fn formats_std_sources_idempotently() {
    let mut sources = Vec::new();
    collect_zn(&std_dir(), &mut sources);
    assert!(!sources.is_empty(), "no std sources found");

    for path in sources {
        let source = fs::read_to_string(&path).expect("std source should be readable");
        let formatted =
            format_source(&source).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let again =
            format_source(&formatted).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert_eq!(again, formatted, "{} is not idempotent", path.display());
    }
}

fn std_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../lib/std")
}

fn collect_zn(path: &Path, sources: &mut Vec<PathBuf>) {
    if path.is_dir() {
        for entry in fs::read_dir(path).expect("directory should be readable") {
            collect_zn(&entry.expect("entry should be readable").path(), sources);
        }
    } else if path.extension().is_some_and(|extension| extension == "zn") {
        sources.push(path.to_path_buf());
    }
}

#[test]
fn preserves_if_expression_line_breaks() {
    check(
        "fn f() {\n  const a = if (x)\n    1\n  else\n    2;\n}\n",
        "fn f() {\n  const a = if (x)\n    1\n  else\n    2;\n}\n",
    );

    check(
        "fn f() {\n  const a = if (x) 1 else 2;\n}\n",
        "fn f() {\n  const a = if (x) 1 else 2;\n}\n",
    );
}

#[test]
fn keeps_semicolon_on_trailing_if_statement() {
    check(
        "fn f() {\n  if (a)\n    run();\n}\n",
        "fn f() {\n  if (a)\n    run();\n}\n",
    );

    check(
        "fn f() {\n  if (a)\n    run()\n  else\n    stop();\n}\n",
        "fn f() {\n  if (a)\n    run()\n  else\n    stop();\n}\n",
    );

    check(
        "fn f() {\n  if (a)\n    1\n}\n",
        "fn f() {\n  if (a)\n    1\n}\n",
    );
}

#[test]
fn keeps_blocks_in_switch_arms() {
    check(
        "fn f() {\n  switch (self.next()) {\n    .Some(item) => {\n      if (x)\n        best = item;\n    },\n    .None => { break; },\n  }\n}\n",
        "fn f() {\n  switch (self.next()) {\n    .Some(item) => {\n      if (x)\n        best = item;\n    },\n    .None => {\n      break;\n    },\n  }\n}\n",
    );
}

#[test]
fn escapes_char_literals_in_patterns() {
    let source = concat!(
        "fn f(c: char) i32 {\n",
        "  switch (c) {\n",
        "    '\\\\' => 1,\n",
        "    '\\'' => 2,\n",
        "    '\\n' => 3,\n",
        "    '\\0' => 4,\n",
        "    '\\x07' => 5,\n",
        "    '\\u{7f}' => 6,\n",
        "    'λ' => 7,\n",
        "    'a'..='z' => 8,\n",
        "    _ => 0,\n",
        "  }\n",
        "}\n",
    );
    let expected = concat!(
        "fn f(c: char) i32 {\n",
        "  switch (c) {\n",
        "    '\\\\' => 1,\n",
        "    '\\'' => 2,\n",
        "    '\\n' => 3,\n",
        "    '\\0' => 4,\n",
        "    '\\a' => 5,\n",
        "    '\\u{7f}' => 6,\n",
        "    'λ' => 7,\n",
        "    'a'..='z' => 8,\n",
        "    _ => 0,\n",
        "  }\n",
        "}\n",
    );

    check(source, expected);
}

#[test]
fn escapes_byte_char_literals_in_patterns() {
    let source = concat!(
        "fn f(c: u8) i32 {\n",
        "  switch (c) {\n",
        "    b'\\\\' => 1,\n",
        "    b'\\x80' => 2,\n",
        "    b'\\n' => 3,\n",
        "    b'\\'' => 4,\n",
        "    _ => 0,\n",
        "  }\n",
        "}\n",
    );
    let expected = concat!(
        "fn f(c: u8) i32 {\n",
        "  switch (c) {\n",
        "    b'\\\\' => 1,\n",
        "    b'\\x80' => 2,\n",
        "    b'\\n' => 3,\n",
        "    b'\\'' => 4,\n",
        "    _ => 0,\n",
        "  }\n",
        "}\n",
    );

    check(source, expected);
}

#[test]
fn keeps_switch_string_patterns_quoted() {
    check(
        "fn f(x: String) i32 {\n  switch (x) {\n    \"int\" => 1,\n    _ => 0,\n  }\n}\n",
        "fn f(x: String) i32 {\n  switch (x) {\n    \"int\" => 1,\n    _ => 0,\n  }\n}\n",
    );
}

#[test]
fn keeps_comments_in_switch_arms() {
    check(
        concat!(
            "fn f(x: i32) i32 {\n",
            "    switch (x) {\n",
            "        // 123123\n\n",
            "        // 123\n\n",
            "        // int => Option.Some(Self.Int),\n",
            "        1 => 2,\n",
            "        // trailing\n",
            "        _ => 0,\n",
            "    }\n",
            "}\n",
        ),
        concat!(
            "fn f(x: i32) i32 {\n",
            "  switch (x) {\n",
            "    // 123123\n\n",
            "    // 123\n\n",
            "    // int => Option.Some(Self.Int),\n",
            "    1 => 2,\n",
            "    // trailing\n",
            "    _ => 0,\n",
            "  }\n",
            "}\n",
        ),
    );
}

#[test]
fn keeps_generics_before_interface_name() {
    check(
        "pub interface[Rhs] Add {\n  pub fn add(*const self, rhs: Rhs) Self;\n}\n",
        "pub interface[Rhs] Add {\n  pub fn add(*const self, rhs: Rhs) Self;\n}\n",
    );

    check(
        "pub interface[T] Sliceable {\n  pub fn slice(*const self, range: Range) []T;\n}\n",
        "pub interface[T] Sliceable {\n  pub fn slice(*const self, range: Range) []T;\n}\n",
    );
}
