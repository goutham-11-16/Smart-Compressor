Write-Host "Building SmartCompress Rust core (release)..."
cargo build --workspace --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Write-Host "Running workspace tests..."
cargo test --workspace
