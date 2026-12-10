---
name: kora-flutter-screen
description: >-
  Build one thin Flutter screen or feature slice in a Kora app, wired only to kora_ui tokens and primitives and to the Rust Command Bus through a repository. Use for "build the X screen", "add a screen for", "wire this command into the UI", "add a feature folder", or any Flutter UI work in apps/kora_* such as kora-scan/apps/kora_scan. Enforces no hard-coded values, no raw Material widgets, localised strings, Riverpod notifiers, sealed failures and widget tests against an in-memory repository.
---

# Kora Flutter screen

Checked against kora-ui `ef81a13` and kora-scan `7a1d6d0` on 2026-12-09. If a name below no longer exists, trust the code, then fix this skill at the suite root.

You are the **implementer**. Work from `specs/*.md` and the existing code. Read the repository's `AGENTS.md` first. The Rust command the screen needs must already exist (`kora-rust-command`); if it does not, build the screen against the in-memory repository and say so.

## Shape of a feature

```
lib/features/<feature>/
  domain/        freezed entities, sealed <Feature>Failure, <Feature>Repository interface
  data/          Bridge<Feature>Repository (only place that imports lib/src/rust/),
                 Memory<Feature>Repository, <feature>_providers.dart
  presentation/  <feature>_controller.dart (@riverpod AsyncNotifier),
                 <feature>_screen.dart, sheets and private sub-widgets
```

`lib/features/vault/` in `kora-scan` is the reference slice. Copy its structure.

## Steps

1. **Look first.** Search `lib/features/` and `git log` for the same screen or a near one, and open every `kora_ui` primitive you plan to use. Reuse before you add.
2. **Domain.** Add or extend the freezed entity and the repository interface. Every method returns `Future<Result<T, <Feature>Failure>>` (`lib/app/result.dart`). Add a sealed failure case only when the UI must react differently to it. A cancellable operation needs a case for `command.cancelled`.
3. **Data.** Implement the method in `Bridge…Repository`: call the generated API, map DTO to entity, catch the generated failure type and map its `code` to a sealed failure in one `switch` with a fallback. Implement the same method in `Memory…Repository` with the same rules, so tests need no Rust.
4. **Controller.** A `@riverpod` class whose `build()` loads through the repository and whose methods dispatch one command each, then `ref.invalidateSelf()`. No widget types, no `BuildContext`, no bridge imports.
5. **Strings.** Add every label, hint, message and failure text to `lib/l10n/app_en.arb` and run `flutter gen-l10n`. No string literal reaches a widget. Our own wording only.
6. **Screen.** Build it from the spec's control inventory: every row is a control, gesture or state on the screen, and every touch has a non-gesture alternative. A `ConsumerWidget` that:
   - starts from `KoraScaffold`;
   - turns the `AsyncValue<Result<..>>` into a `KoraLoadState` and renders it with `KoraAsyncView`, giving loading, empty (`KoraEmptyState`), error with retry, and data;
   - uses only `kora_ui` primitives: `KoraButton`, `KoraInput`, `KoraListItem`, `KoraStatusBanner`, `KoraBottomSheet.show`, `KoraActionSheet.show`, `KoraConfirmSheet.show`, `KoraProgress`, `KoraSegmentedChoice`, `KoraTileGrid`, `LifetimeUnlockGate`;
   - reads every colour, gap, radius, text style and duration from `context.kora`;
   - maps failures to text with an exhaustive `switch` on the sealed type.
7. **Missing primitive?** Add it to `kora-ui/packages/kora_ui` first, with a widget test, export it from `lib/kora_ui.dart`, and commit there. Do not build a one-off in the app.
8. **Route.** Add a path constant to `AppRoutes` and a `GoRoute` in `lib/app/router.dart`.
9. **Platform capability?** (camera, files, share, purchase) Define or reuse an interface (`KoraFilePicker`, `LifetimeUnlockStore`), implement the plugin adapter under the feature's `data/`, provide it with Riverpod, and use the in-memory implementation in tests. Ask for permission at the moment of use, after a plain explanation; a denial leads to a usable screen.
10. **Generate.** `dart run build_runner build --delete-conflicting-outputs`. Commit generated files.
11. **Tests.** In `test/features/<feature>/`, pump the screen in a `ProviderScope` that overrides the repository provider with the memory one. One test per state and per user-visible rule: empty, data, each failure with its message, and each action's visible result. Find text through `AppLocalizationsEn`, not copied literals.
12. **Checks**, from the app folder:

    ```bash
    dart format --set-exit-if-changed lib test test_bridge
    flutter analyze --fatal-infos
    flutter test
    ```

## Refuse to write

- `Color(0x…)`, `Colors.*`, `EdgeInsets.all(16)`, `SizedBox(height: 8)`, `BorderRadius.circular(12)`, `TextStyle(fontSize: …)`, `Duration(milliseconds: …)` in app code.
- `Scaffold`, `AppBar`, `ElevatedButton`, `FilledButton`, `TextButton`, `OutlinedButton`, `TextField`, `showModalBottomSheet`, `showDialog`, `AlertDialog`, `SnackBar` in app code.
- `import 'package:flutter/material.dart'` (deprecated; use `package:material_ui/material_ui.dart`).
- Bridge imports, file or database access, `DateTime.now()` or business rules inside `presentation/`.
- Helper methods that return `Widget`; `build()` over 80 lines; files over 250 lines.
- `// ignore`, `dynamic`, `print`, hand-edited generated files.
