# kora-core

The shared headless Rust engine behind every Kora app. It holds capability, never app behaviour.

| Crate | What it does |
| --- | --- |
| `kora-command` | The typed command bus: one plain type per command, one handler each, every dispatch observable, plus cancellable jobs |
| `kora-storage` | One SQLCipher-encrypted SQLite database per app, with human-locked, hash-checked migrations, and an encrypted file store |
| `kora-engine` | Builds an app's engine from the bus and storage, with the shared settings and engine commands |

Apps add their own commands in their own repositories and reach the engine through `flutter_rust_bridge`. The rules every change follows are in [`AGENTS.md`](AGENTS.md).

## Building

You need Rust from [rustup](https://rustup.rs); the version is pinned in `rust-toolchain.toml`.

```sh
cargo build --workspace --locked
```

## Checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo deny check
```

## The Kora suite

Kora is a set of free, open-source, offline-first phone apps that share one Rust engine and one Flutter design system. Each part lives in its own repository:

| Repository | What it is |
| --- | --- |
| [kora-core](https://github.com/kora-kit/kora-core) | Shared Rust engine: typed command bus and encrypted SQLite storage |
| [kora-ui](https://github.com/kora-kit/kora-ui) | Shared Flutter design system: tokens, theme and components |
| [kora-scan](https://github.com/kora-kit/kora-scan) | Kora Scan, an offline document scanner |
| [kora-clean](https://github.com/kora-kit/kora-clean) | Kora Clean, a photo and video library cleaner |
| [kora-remote](https://github.com/kora-kit/kora-remote) | Kora Remote, a remote for your own TVs and streaming devices |

Website: [kora-kit.github.io](https://kora-kit.github.io)

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT License ([LICENSE-MIT](LICENSE-MIT))

at your option. Third-party material and its licences are listed in [ATTRIBUTION.md](ATTRIBUTION.md) and [NOTICE](NOTICE).

Unless you state otherwise, any contribution you submit for inclusion in this repository is dual licensed as above, without any additional terms or conditions.
