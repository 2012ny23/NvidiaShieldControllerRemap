# Contributing

Hardware reports help most: see [KNOWN_ISSUES.md](KNOWN_ISSUES.md).

## Before a pull request

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
node --test browser/chrome/test/*.test.js
python3 scripts/check_mapping_against_spec.py
```

- The mapping exists twice: `src/core` (Rust) and `browser/chrome/core.js`. Change both, and keep
  `tests/fixtures/synthetic_capture.txt` passing in both.
- The version must match in `Cargo.toml`, `browser/chrome/manifest.json` and
  `browser/chrome/core.js`.
- No controller? Use the [simulator](docs/simulator.md).
- Say what you tested on real hardware and what you did not. Update `docs/test-results.md`.
- Changes must not require turning off System Integrity Protection, Secure Boot or driver signature
  checks.

The code layout is described in [docs/architecture.md](docs/architecture.md).

## Releases

Run the *Release* workflow on GitHub, or push a tag such as `v1.0.4`. It takes the version from
`Cargo.toml` and publishes a pre-release with every package. It then updates the download
links in the README by itself, so do not change those by hand.
