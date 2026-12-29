#!/usr/bin/env bash
# Builds the crate as `cargo package` makes it from an empty project, without
# features and once for each feature. The project has no lock file, so cargo takes the newest version
# that each requirement of the crate allows, as it does for a new consumer.
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo package --no-verify --allow-dirty -p anomapay-spl-token-forwarder-bindings
version="$(cargo pkgid -p anomapay-spl-token-forwarder-bindings | sed 's/.*[#@]//')"
target="$PWD/target"
consumer="$(mktemp -d)"
trap 'rm -rf "$consumer"' EXIT
tar -xzf "$target/package/anomapay-spl-token-forwarder-bindings-$version.crate" -C "$consumer"
for features in '' '"solana"' '"rpc"'; do
  project="$consumer/project"
  mkdir -p "$project/src"
  cat > "$project/Cargo.toml" <<TOML
[package]
name = "consumer"
version = "0.0.0"
edition = "2021"

[dependencies]
anomapay-spl-token-forwarder-bindings = { path = "../anomapay-spl-token-forwarder-bindings-$version", default-features = false, features = [$features] }

[workspace]
TOML
  echo "pub use anomapay_spl_token_forwarder_bindings as forwarder;" > "$project/src/lib.rs"
  (cd "$project" && CARGO_TARGET_DIR="$target/consumer" cargo check)
  echo "features [$features]: ok"
done
