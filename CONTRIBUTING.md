# Contributing

Thank you for helping. Kora is built in the open, under a few firm rules:

- **Clean room.** Learn only from public specifications and documentation. Never copy code, text, icons or presets from another app, and never decompile or inspect another app's binaries.
- **Licences.** Code is `MIT OR Apache-2.0`. No GPL, LGPL or AGPL code or dependencies; `cargo deny check` enforces the allowed list.
- **Offline first.** No feature may need the network, and nothing leaves the phone unless the person chooses it.
- **Locked schemas.** Database migrations are reviewed and locked by the maintainer. Propose a schema change as SQL in your pull request; do not edit a committed migration or a `schema.lock`.
- **Checks.** Run the checks in the README before you open a pull request.

The full rules are in [`AGENTS.md`](AGENTS.md). Open an issue first for anything larger than a small fix, so we can agree on the approach.
