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

run:
    cargo run -p simrack-desktop

cli *args:
    cargo run -p simrack-cli -- {{args}}

fake:
    SIMRACK_FAKE=1 cargo run -p simrack-desktop

perf:
    @echo "perf budgets: implemented in M3-07"

web:
    pnpm turbo run lint typecheck build

it-ios:
    cargo test -p simrack-ios -- --ignored

it-android:
    cargo test -p simrack-android -- --ignored
