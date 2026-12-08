default:
    @just --list

fmt:
    cargo fmt --all

fmt-check:
    cargo fmt --all -- --check

lint:
    cargo clippy --workspace --all-targets -- -D warnings -D clippy::unwrap_used -D clippy::expect_used

test:
    cargo test --workspace

deny:
    cargo deny check

verify: fmt-check lint test deny

bundle:
    cargo build -p simrack-desktop
    ./scripts/macos/bundle.sh debug

run: bundle
    "target/debug/SimRack.app/Contents/MacOS/simrack-desktop"

app: bundle
    open "target/debug/SimRack.app"

cli *args:
    cargo run -p simrack-cli -- {{args}}

fake: bundle
    SIMRACK_FAKE=1 "target/debug/SimRack.app/Contents/MacOS/simrack-desktop"

perf:
    ./scripts/perf/run.sh

web:
    pnpm turbo run lint typecheck build

it-ios:
    cargo test -p simrack-ios -- --ignored

it-android:
    cargo test -p simrack-android -- --ignored
