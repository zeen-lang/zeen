#!/usr/bin/env sh
set -eu

# Builds the release formatter binary. It shares only the parser crates with
# the compiler and needs no LLVM.
#
# The archive version comes from the compiler workspace; the formatter crate
# version must match it or the release mixes versions.

cd "$(dirname "$0")/../fmt"

COMPILER_VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' ../compiler/Cargo.toml | head -n 1)"
FMT_VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"

if [ "$COMPILER_VERSION" != "$FMT_VERSION" ]; then
    echo "version drift: compiler $COMPILER_VERSION != fmt $FMT_VERSION" >&2
    exit 1
fi

cargo build --release
