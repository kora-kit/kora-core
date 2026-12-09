---
name: brick-rust-command
description: >-
  Scaffold one typed command on the Brick Command Bus (brick-command), expose it through the app's flutter_rust_bridge v2 api module, regenerate the Dart bindings, and write behavioural tests. Use when adding or changing engine behaviour in brick-core or in an app domain crate such as brick-scan/crates/brick-scan-domain: "add a command", "implement scan.pdf.merge", "expose X to Flutter", "regenerate the bridge", or when a spec in specs/*.md lists a command that does not exist yet.
---

# Brick Rust command

Checked against brick-core `0b176c8` and brick-scan `7a1d6d0` on 2026-12-09. If a name below no longer exists, trust the code, then fix this skill at the suite root.

You are the **implementer**. Work only from `specs/*.md`, public documents and the code. Never operate or inspect a competitor app in this session. Read the repository's `AGENTS.md` first.

## Decide where the command lives

- Suite-wide behaviour every app needs: `brick-core/crates/brick-engine/src/core_commands.rs`, named `core.<noun>.<verb>`. There is no bridge here; skip steps 5 and 6.
- App behaviour: `<app>/crates/<app>-domain/src/commands/<noun>.rs`, re-exported and registered in `commands/mod.rs`, named `<app>.<noun>.<verb>` exactly as in the spec's Commands table.
- Before writing, search `git log` and the crate for the same command or a near one. If it exists, extend or reuse it and say so.

## Steps

1. **Check the spec.** Find the command's row and its behaviour section. If there is none, stop and ask for `brick-clean-room-spec` first.
2. **Write the tests first** in `tests/it/main.rs` (one integration binary per crate). Test through the public surface: `Engine::dispatch` in brick-core, the `api` type (for example `ScanEngine`) in an app crate. Each test states one invariant as a relation: what persists, what is rejected and leaves no trace, what stays unchanged. Use `tempfile` and a fixed 32-byte key. No exact values we chose, no timings.
3. **Define the command.**

   ```rust
   pub struct MergeDocuments { pub ids: Vec<String> }

   impl Command for MergeDocuments {
       const NAME: &'static str = "scan.pdf.merge";
       type Output = Document;
   }
   ```

   Plain owned fields. Output is a domain type, never a tuple or JSON.
4. **Write and register the handler** in the crate's `register` function (`register(bus, context: &ScanContext)` in brick-scan, `register_core(bus, store, jobs)` in brick-core). Open each type you use before relying on it:

   ```rust
   let c = context.clone();
   bus.register(move |command: MergeDocuments| combine::merge_documents(&c, command))?;
   ```

   - Validate input first and return `CommandError::invalid::<C>(..)`; an operation that fails after validation returns `CommandError::failed::<C>(..)`. Bound every size and count.
   - Reach storage only through `context.store.command::<C, _>(|store| ..)`; use `store.transaction` when more than one statement must succeed together. Files go through `context.files` (`FileStore`, encrypted), never raw paths.
   - Something not built yet returns `CommandError::unsupported::<C>(..)`, never a fake success.
   - No `unwrap`, `expect`, `panic!`, `todo!`, indexing that can go out of range, or `unsafe`.
   - New ids are `Uuid::now_v7()`. Times are UTC seconds.
5. **Expose it on the bridge** in `src/api/`: one method on the opaque engine type, over owned DTOs defined in the same module, returning `Result<Dto, ScanFailure>` (or the app's failure type). Map with `From`. A new error case gets a stable code in `EngineError::code()`; codes are never renamed. Long work uses the shared job support (`JobContext::advance`, `CancelToken`, error code `command.cancelled`); the app exposes it as tickets (`new_ticket`, `ticket_progress`, `cancel_ticket` on `ScanEngine`) that Dart polls, and the Dart failure union needs a `command.cancelled` case.
6. **Regenerate bindings** from the app folder that holds `flutter_rust_bridge.yaml`:

   ```bash
   ~/Developer/brick-suite/.tools/bin/flutter_rust_bridge_codegen generate
   ```

   Commit `src/frb_generated.rs` and `lib/src/rust/` with the change. Never edit them by hand. The codegen version must equal the pinned `flutter_rust_bridge` (`=2.13.0`).
7. **Schema.** If the command needs a table or column that does not exist, stop. Write the proposed SQL as a new numbered migration in the pull request description, not in `migrations/`. Never edit a committed migration or any `schema.lock`. Continue only after the owner has added the migration and its lock line.
8. **Run the checks** from the repository root and fix what they report:

   ```bash
   cargo fmt --all --check
   cargo clippy --workspace --all-targets --locked -- -D warnings
   cargo test --workspace --locked
   cargo deny check
   ```

   In an app, also build the library and run the bridge tests so the Dart side is proven against real Rust:

   ```bash
   cargo build -p brick_scan_domain --locked
   cd apps/brick_scan && flutter analyze --fatal-infos && flutter test && flutter test test_bridge
   ```
9. **Report** the command name, the spec section it implements, the tests added, and exactly which checks ran.

## Hand-off

The Dart repository method and the screen that uses the command are built with `brick-flutter-screen`.
