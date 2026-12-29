# voice-core Coding Agent Guidelines

This repository is the shared voice capability layer for RimeFlow and SayMint.
It is not an input method. Keep shared contracts and implementations free of
product-specific UI and application state.

## Scope and boundaries

- Shared crates must not depend on Tauri, SayMint application modules, RimeFlow
  client modules, input-method UI, settings, or platform permission code.
- Offline core code must not perform network access, download, signature
  verification, version comparison, or model installation. Callers pass
  explicit model and resource paths.
- Online provider code owns transport and provider protocol only; it must not
  read input-method state, mutate candidates, or block the keyboard input path.
- Platform adapters, candidate rendering, microphone permissions, and text
  insertion stay in the consumer repositories.
- Compatibility implementations for third-party consumer input-method
  endpoints stay outside public shared crates unless explicitly reviewed.

## Repository and dependency rules

- Consumers depend on immutable versioned artifacts with checksums, never on
  relative source paths.
- Keep one-way dependency direction: `voice-core` never imports SayMint,
  RimeFlow, or a client fork.
- Do not copy generated model weights or large binary assets into this
  repository. Model and runtime artifacts belong in dedicated release assets.
- Do not create a second release channel for every consumer. Source tags,
  runtime binaries, and model weights have separate version streams.
- Preserve backward compatibility where possible; breaking API changes must
  increment the documented API version and leave a migration window.

## Status and documentation

- Clearly distinguish implemented, validated, planned, and unverified work.
  Never claim a build, device test, or benchmark that was not run.
- Update the relevant document under `docs/` with behavior or contract changes.
- Keep user-visible or security-sensitive boundaries explicit; do not hide
  compatibility or privacy limitations behind vague wording.
- Do not include real protocol keys, tokens, device identifiers, audio, or
  user data in docs, fixtures, logs, or commit history.

## Security and privacy

- Do not design new cryptography or authentication protocols ad hoc. Existing
  mature primitives may be reused only after review.
- Never embed long-lived API keys or secrets in a public client. Prefer
  user-supplied keys, short-lived tokens, or a server-side relay.
- Do not log PCM audio, recognized text, voiceprints, device identities, or
  authentication material.
- Voice capture is push-to-talk or explicit session based; no always-on
  listening. Consumers remain responsible for secure-field suppression and
  user consent.
- Any offline runtime download must be integrity-checked and signature-verified
  by the consumer runtime manager before execution.

## File deletion rule

Do not use recursive, wildcard, glob, pipeline, or find-based deletion.
Delete only one explicit regular file path at a time after confirming it.
Do not delete directories.

Build/cache directories on the explicit whitelist may be cleaned only when
idle or when disk space is low, after confirming no tracked files are inside:
`target/`, `node_modules/`, `dist/` when untracked, and session-created
temporary test directories. Clean `target/` with the manifest path; never
assume a repository root has `Cargo.toml`.

## Verification

- Rust workspace changes: formatting, clippy with warnings denied, and tests
  for the affected crates.
- Contract changes: add golden fixtures or compile-time consumer fixtures and
  record the consumer version pinned for testing.
- Platform/native changes: verify target ABI, artifact checksum, and at least
  one real consumer smoke test; record what could not be run.
- Documentation-only changes: check local Markdown links and whitespace.
