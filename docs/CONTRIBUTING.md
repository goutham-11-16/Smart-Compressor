# Contributing to SmartCompress

1. Keep shared media, metadata, and compression logic inside the Rust crates under `crates/`.
2. Never overwrite user source files in any code path.
3. Never silently mark unverified or missing metadata as `preserved`.
4. Run `cargo test --workspace` before submitting changes.
