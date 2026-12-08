# Shortcuts for the commands in README.md and CONTRIBUTING.md. Optional: plain cargo and npm work the same.
# Run `just --list` to see them.

[private]
default:
    @just --list

# Run the desktop app in the fast profile, for the edit loop.
run:
    cargo run -p nexus-desktop-gpui --locked --profile fast

# Run the desktop app in release, to judge how it feels.
release:
    cargo run -p nexus-desktop-gpui --locked --release

# Format the Rust code.
fmt:
    cargo fmt

# The checks to run before you push: format, clippy, and the desktop app's architecture ratchet.
check:
    cargo fmt --check
    cargo clippy --locked --all-targets
    python3 apps/desktop/scripts/architecture_check.py

# The Rust tests, then the kit's and the phone app's tests (needs `npm ci` once).
test:
    cargo test --locked
    npm test

# Lint the Markdown with the repository's .markdownlint.jsonc. Third-party license texts stay as written.
lint-md:
    npx -y markdownlint-cli2 "**/*.md" "!**/node_modules/**" "!vendor/**" "!target/**" "!apps/desktop/licenses/**"
