# Zeen Style Guide

Use this default source code style for the Zeen programming language.

## Naming

Identifiers follow these conventions.

- Functions, methods, fields, locals (local `let`/`const`, modules: `snake_case`.
- Types, interfaces, enum variants: `PascalCase`.
- Global constants (`const` in declarations and `comptime`): `PascalCase`.
- C FFI constants: keep the name from the C header.
- Generic parameters: short uppercase names such as `T`, `U`, `K`, `V`.
- Macros: lowercase, written as `@name`.

## Formatting conventions

### Indentation and line width

- Use spaces, no tabs.
- Use 2 spaces per indentation level.
- The maximum line width is 100 characters. String literals, URLs, and comments are exempt.
- A continuation line adds 1 indentation level. Do not align under the previous token.
- Do not leave trailing whitespace on any line, including blank and comment lines.

Use block indentation, not visual indentation.

```zeen
// correct
call(
  first_argument,
  second_argument,
);

// incorrect
call(first_argument,
     second_argument);
```

### Trailing commas

A comma-separated list that spans several lines ends with a trailing comma. A list on a single line has no trailing
comma.

```zeen
const pair = {1, 2};

const point: Point = .{
  .x = 0,
  .y = 0,
};

const a: Point = .{ .x = 1, .y = 2 };

const b: Point = .{
  .x = 1,
  .y = 2,
};
```

The rule applies to function parameters, call arguments, array literals, struct fields, enum variants, and interface
members. A multiline list keeps 1 item per line and puts the closing bracket or brace on its own line at the parent
indentation.

### Blank lines

- Separate top level declarations with 1 blank line.
- Separate methods inside an `implement` block with 1 blank line.
- Inside a body, keep 1 blank line where the code separates logical groups.
- Collapse 2 or more consecutive blank lines to 1.
- Do not put a blank line at the start or end of a block.
- Do not put a blank line between a doc comment and the declaration it documents.

### Sorting

Sort `use` declarations alphabetically inside a contiguous group. Preserve the order of groups separated by blank
lines.

```zeen
use std.fs;
use std.string;
use std.terminal;

use core.option;
```

Compare full written paths character by character. `_` sorts before letters. Numeric suffixes compare by value, so `x8`
comes before `x16`.

### Comments

- Use `//` line comments. Use `/* ... */` only when a block comment is already present.
- Put 1 space after the comment sigil.
- Put a comment on its own line, indented with the code it belongs to.
- Put 2 spaces before `//` when a comment follows code.
- Do not reflow, reword, or join comment text. Change indentation only.
- Keep `///` doc comments directly above the declaration. Remove a blank line between a doc comment and its
  declaration.
- Preserve block comment content. Adjust the indentation of the first line only.

```zeen
// Walks the tree and prints each entry.
fn walk(path: []const char) Result[void, IoError] {
  const entries = Fs.read_dir(path)?;

  for (entry : entries.into_iter()) {
    @println("{}", entry.get_name());  // name only
  }

  Result.Ok(.{})
}
```

A comment block placed before a declaration belongs to that declaration.

### Inline and multiline constructs

Keep a construct on a single line when it fits within the width limit and contains no multiline child. Otherwise
expand it. This applies to struct literals, arrays, `if` expressions, and function bodies. A trailing comma always
expands the list.

## Items

### `use` declarations

- Write 1 `use` declaration per line.
- Write `pub use` for re-exports and `use` otherwise.
- Sort inside a contiguous group as described above.
- Leave a blank line between the last `use` and the first declaration.

### Functions

- Put the opening brace on the same line as the signature.
- Put no space between the function name and `(`.
- Put no space before `:` in a parameter and 1 space after it.
- Separate parameters with `, `.
- Put 1 space before the return type.
- Attach generic parameters to the name: `fn map[T](...)`.
- Write an empty body as `{}`.

```zeen
pub fn new(root: []const char) Self {
  Self {
    .root = root,
    .depth = 0,
  }
}

fn noop() {}
```

A `where` clause starts on its own line, 1 indentation level below the signature. A single clause keeps `where`
and the clause on that line. 2 or more clauses put `where` on its own line and indent each clause 1 more level.
Separate clauses with commas. Put the opening brace after the last clause.

```zeen
pub fn extend[I: Iterator](*self, source: I)
  where I.Item = T {
  // ...
}

fn transform[T, U](value: T, f: fn(T) U) U
  where
    T: Copy,
    U: Copy {
  f(value)
}
```

### Structs, enums and interfaces

- Put the opening brace on the same line as the name.
- Write 1 field or variant per line.
- Use a trailing comma in a multiline list.
- Write an empty body as `{}`.
- Declare methods directly in the type body when the struct has no fields.
- Put methods and associated aliases in an `implement` block when the type has fields.

```zeen
pub struct Point {
  x: i32,
  y: i32,
}

pub enum Shape {
  Empty,
  Circle: f64,
  Rect: {
    width: f64,
    height: f64,
  },
}

pub interface Draw {
  fn draw(*const self) void;
}

implement Point {
  pub fn new() Self {
    Self {
      .x = 0,
      .y = 0,
    }
  }
}

pub struct Helpers {
  pub fn twice(value: i32) i32 {
    value * 2
  }
}
```

### Visibility and modifiers

Write `pub` first: `pub fn`, `pub struct`, `pub enum`, `pub interface`, `pub alias`, `pub const`. Write `extern`
after `pub` where it applies. Do not reorder declarations.

### `comptime`

`comptime` declarations use the same layout as their runtime counterparts. Constant names use PascalCase. A
`comptime` block follows the block statement rules.

```zeen
pub comptime PI = 3.141592653589793;

comptime InitialListCapacity = 4;

comptime fn twice(value: comptime_int) comptime_int {
  value * 2
}
```

### Preprocessor directives

- Put no space between `@` and the directive name.
- Put no space before `[`.
- Separate values with ` | `.
- Put the opening brace on the same line.
- Put `else` on the same line as the closing brace.

```zeen
@os[linux | android] {
  comptime Separator = "/";
} else @os[windows] {
  comptime Separator = "\\";
}
```

## Types

- Put no spaces around `*`, `[*]`, `[N]`, `[]`, or generic brackets.
- Put 1 space after `:` in a field, parameter, or `let` annotation.
- Attach generic arguments directly to the type: `List[T]`, `Result[void, IoError]`.
- Put a space between `fn` and the parameter list, and before the return type: `fn(i32) bool`.
- Write `typeof` with an expression in parentheses: `typeof call()`.
- Put the array length inside the brackets: `[N]T`, `[0]u8`.

```zeen
let value: *const T = pointer;
let slice: []const char = "text";
let many: [*]u8 = buffer;
let grid: [4][4]i32 = @uninit();
let callback: fn(i32) bool = is_positive;
```

## Statements

### Semicolons

- A `let`, `const`, assignment, `return`, `break`, `continue`, or expression statement ends with a semicolon.
- An `if`, `while`, or `for` in statement position does not take a semicolon after a block.

```zeen
if (ready) {
  run();
}

while (index < len) {
  index += 1;
}

for (item : items) {
  use(item);
}
```

- A single statement branch keeps the semicolon on that statement. The `if` itself adds nothing.

```zeen
if (ready)
  run();

if (ready)
  @println("ready");
```

- An `if` in expression position does not control the semicolon. The enclosing statement supplies it.

```zeen
const value = if (ready) 1 else 0;

let label = if (ready)
  "yes"
else
  "no";
```

- A `switch` in statement position does not take a semicolon after the closing brace.
- A bare block statement does not take a semicolon.
- An `implement` block does not take a semicolon.

### Blocks

- Put the opening brace on the same line as the header.
- Put the closing brace on its own line at the parent indentation.
- Write an empty block as `{}`.
- A block contains 1 statement or many.
- Use braces when the body has more than 1 statement or spans several lines.

### `if` and `else`

- Put `else` on the same line as the closing `}` when both branches are blocks.
- Keep an `else if` chain with 1 branch header per line.
- Keep a short expression form on a single line when it fits.
- A long expression form puts each branch 1 level below the statement and aligns `else` with the statement start.

```zeen
if (ready) {
  run();
} else if (waiting) {
  wait();
} else {
  stop();
}

const value = if (ready) 1 else 0;

const label = if (long_condition)
  "first"
else
  "second";
```

Use a block for a branch with more than 1 statement or a body that spans several lines. Use a single statement for
1 short statement.

### Loops

- Put the loop label before the keyword: `outer: for (...) { ... }`.
- Put a `while` update in `: (...)` after the condition.
- Put a loop `else` on the same line as the closing brace.
- A single statement body keeps its own semicolon and has no block.

```zeen
while (index < len) : (index += 1) {
  use(index);
}

for (item : items) {
  if (item.ready)
    run(item);
} else {
  @println("empty");
}
```

### `switch`

- Write 1 arm per line.
- Put a space around `=>`.
- Separate arms with a comma.
- Keep a simple arm body on the arm line.
- Expand a block arm when it contains a statement that ends with a semicolon. Otherwise keep it on a single line.

```zeen
switch (value) {
  0 => "zero",
  1..9 => "small",
  _ => {
    @println("large");
    "large"
  },
}
```

Write an arm body with a single expression on the arm line. Write an arm body with statements as a block, 1 statement
per line, with the closing brace and comma on their own lines.

```zeen
.Some(v) => {
  push(v);
},
```

### `let` and `const`

- Put 1 space around `=`.
- Keep the type annotation before `=`.
- Use the annotated short struct form when the type is known: `let p: Point = .{ .x = 1 }`.
- Write a type annotation when the type is not clear from the initializer.

```zeen
let count: usize = 0;
const name = "zeen";
let point: Point = .{
  .x = 0,
  .y = 0,
};
```

## Expressions

### Spacing

- Put 1 space around binary operators: `a + b`, `a == b`, `a && b`.
- Put no space after unary operators: `!ready`, `-value`, `*pointer`, `&value`.
- Attach `?` to the expression: `value?`.
- Put no spaces around ranges: `0..N`, `start..end`.
- Put no spaces inside `()` or `[]`.
- Put 1 space after a comma.
- Put no space before `(` in a call or before `[` in an index.

```zeen
const sum = a + b * c;
const ok = !failed && count > 0;
const tail = values[1..];
const item = list[index];
```

### Calls and method chains

A call that fits is on a single line. A call with arguments that do not fit puts each argument on its own line,
indents them 1 level, adds a trailing comma, and puts `)` on its own line.

A method chain that does not fit puts each call on its own line, with the dot at the start of the line, indented 1
level from the receiver.

```zeen
const text = TerminalStyle.new()
  .fg(TerminalColor.Red)
  .bold()
  .paint(message);

const result = compute(
  first_argument,
  second_argument,
  third_argument,
);
```

### Conditions

A condition that does not fit breaks after `(` and puts each operand on its own line. Operators stay at the start of
the continuation line. The closing `)` aligns with `if`, `while`, or the enclosing call.

```zeen
if (
  capacity < 1
  || len < 1
  || index >= len
) {
  return Option.None;
}
```

### Struct and array literals

- Keep a short literal on a single line: `.{ .x = 1, .y = 2 }`, `{1, 2, 3}`.
- Expand a long literal to 1 field or element per line with a trailing comma.
- A trailing comma marks the list as multiline.
- Use `.{ ... }` when an expected type fixes the struct type. Use `Type { ... }` otherwise.

```zeen
const origin: Point = .{ .x = 0, .y = 0 };

const path: Point = .{
  .x = start_x,
  .y = start_y,
};

const numbers = {1, 2, 3};
const buffer: [4]u8 = {0, 0, 0, 0};
```

### Macros

Write builtin macros with no space: `@format(...)`, `@println(...)`, `@panic(...)`, `@as(T, value)`,
`@sizeof(T)`. Arguments follow the call layout rules.

### Ranges

Put no spaces around `..`. A range with an open end keeps the open side empty: `[1..]`, `[..end]`, `[..]`.
