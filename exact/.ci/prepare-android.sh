#!/bin/sh
set -eu

exact_checkout=$(mktemp -d "${TMPDIR:-/tmp}/honoka-exact-sdk.XXXXXX")
git -C "$exact_checkout" init --quiet
git -C "$exact_checkout" fetch --quiet --depth 1 https://github.com/expo/exact.git "$EXACT_REF"
git -C "$exact_checkout" checkout --quiet --detach FETCH_HEAD
bun install --frozen-lockfile --cwd "$exact_checkout"

if ! command -v rustup >/dev/null 2>&1; then
  curl --proto '=https' --tlsv1.2 --fail --silent --show-error https://sh.rustup.rs -o "$exact_checkout/rustup-init.sh"
  sh "$exact_checkout/rustup-init.sh" -y --profile minimal --default-toolchain none --no-modify-path
fi
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
toolchain=$(sed -n 's/^channel = "\([^"]*\)"$/\1/p' "$exact_checkout/rust-toolchain.toml")
rustup toolchain install "$toolchain" --profile minimal --target aarch64-linux-android
cargo "+$toolchain" run --locked --manifest-path "$exact_checkout/vendor/ibex/crates/hermes-lean-sys-installer/Cargo.toml" -- --target aarch64-linux-android
cargo "+$toolchain" fetch --locked --manifest-path "$exact_checkout/Cargo.toml"

set-env EXACT "$exact_checkout"
set-env PATH "$PATH"
