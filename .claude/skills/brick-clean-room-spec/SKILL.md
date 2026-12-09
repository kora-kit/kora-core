---
name: brick-clean-room-spec
description: >-
  Write a clean-room behavioural specification for a Brick app feature in specs/*.md, from user workflows, public documentation and the observed UX of a competitor app used as an ordinary user, documenting every screen, button, gesture and touch. Use when planning a new Brick feature or app, when someone says "spec this", "how should X behave", "what does a competitor do for X", "document every button in X", or before any brick-rust-command or brick-flutter-screen work that has no spec yet. Never decompiles, unpacks, instruments or dumps another app, and never reads GPL/LGPL/AGPL code.
---

# Brick clean-room spec

You are the **observer**. You produce one file: `specs/<topic>.md` in the target app repository (for example `brick-scan/specs/brick-scan-capture.md`). You write no code in this session, and the session that implements the spec must be a different one. If this session has already read Brick source code for the same feature, stop and say so.

## Allowed sources

- What a user sees and does: workflows described by the owner, public help pages, published screenshots, store listings, tutorial videos.
- Public specifications and standards (ISO 32000 for PDF, Unicode, platform HIG and Material guidance), papers and textbooks.
- Running a competitor app on a device as an ordinary user, with inputs we generated or the owner owns, and describing what happens on screen.

## Forbidden

- Reading, unpacking, decompiling, disassembling or instrumenting any app binary, bundle, APK, IPA or web bundle. No traffic capture, debugger, memory inspection, logcat, layout inspector, view-hierarchy or accessibility-tree dumps (`uiautomator dump`, `dumpsys`, Xcode view debugger), and no developer overlays that reveal internals. These dumps show resource ids and class names, which are internals.
- Pointing reverse-engineering tools at another company's app: the `rea` MCP tools, the `reverse-engineer-anything` skill, Frida, jadx, apktool, Ghidra and the like. They MAY be used only on Brick's own builds.
- Reading GPL, LGPL or AGPL source, or any competitor source, whatever its licence.
- Copying strings, help text, UI wording, icons, colours, fonts, presets, templates, sample files or artwork. Paraphrase behaviour in our own words.
- Measuring numbers from a competitor's output (sizes, thresholds, compression levels, timings) to reuse them. That needs the owner's decision first.
- Using remembered internals of a proprietary product (class names, ids, file layouts) that no public document shows.
- Competitor or product names in feature names. Name features by what they do.
- Capturing the device owner's own documents, accounts, contacts, cloud or recent-files screens.
- Committing screenshots or recordings. Captures stay in the gitignored `plan/` folder.

## Observing an app

1. Prepare inputs we made: generated test pages, photos of objects we own, blank documents. Sign in only with a throwaway account the owner created for this.
2. Capture only the app's own screen (`adb exec-out screencap -p`, `adb shell screenrecord`, or the simulator's screenshot). Save to `plan/<topic>/` with a step number in the name.
3. Walk every screen the feature reaches. On each screen, touch every visible control once, then try each gesture on the main surface, then back out. Repeat with no data, one item, many items, a failed input, permission denied, offline and the largest text size.
4. Write what you observed as you go. Do not reconstruct from memory afterwards.

## Control inventory

For every screen, the spec has a table with one row per control or gesture, so that nothing a user can touch is missing:

| # | Element (our words) | Where | Touch | Precondition | Result the user sees | States | Accessibility |
|---|---|---|---|---|---|---|---|

- **Touch** is one of: tap, double tap, long press, drag, swipe (direction), edge swipe, pinch, two-finger rotate, hardware back, keyboard enter, volume key, and "none" for a passive element. A control with several touches gets one row per touch.
- **Result** says what changes on screen, what is saved, what is undoable, any haptic or sound, and where focus goes. Describe motion in plain words ("the page slides left"), never in measured durations or curves.
- **States** lists enabled, disabled (and why), selected, loading, error.
- **Accessibility** gives the role and the label in our own words, and notes whether the touch has a non-gesture alternative.
- Also list what happens on rotation, backgrounding, low storage and an interrupted operation, as rows on the screen where it occurs.

## Writing the spec

1. List the user goals as jobs: "When I …, I want to …, so that …".
2. For each job, gather behaviour from the allowed sources. Note each in a Sources table (title, URL or "owner interview" or "observed on <device>, <app version>", date). Never list a forbidden source.
3. Write these sections, in this order:
   - **Scope**: in and out of this spec.
   - **Principles**: offline-first, privacy, accessibility, the clean-room note.
   - **Screens and controls**: one subsection per screen, each with its control inventory table.
   - **Workflows**: numbered steps from the user's view, with every branch and failure, referring to inventory rows by number.
   - **Behaviours**: one subsection per capability, with numbered, testable MUST / SHOULD / MAY statements, inputs, outputs, limits, and error cases with the user-visible outcome.
   - **Commands**: the Command Bus commands the behaviours imply: name (`<app>.<noun>.<verb>`), input, output, errors. No Rust types, no implementation.
   - **Data**: what is stored and for how long, as entities and fields, marked "proposal, human-locked".
   - **Acceptance checks**: behaviour tests phrased as relations ("output page is no wider than input"), never exact values we chose.
   - **Where Brick differs**: what we deliberately do another way, and why.
   - **Open questions** for the owner.
   - **Sources**.
4. Re-read the spec and remove anything that is not behaviour: code, algorithms copied from an implementation, product wording, measured numbers, product names in feature names.
5. Report the file path, the number of screens and inventory rows, anything you could not reach, and the open questions. Stop.

## Hand-off

The implementer uses `brick-rust-command` for each command in the spec and `brick-flutter-screen` for each screen, citing the spec section and inventory rows in its commit message.
