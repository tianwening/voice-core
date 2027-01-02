# Roadmap

Status: active baseline at `v0.5.0` (2027-01-02). Offline inference, IPC
protocol, helper runtime, distribution contracts, transcript post-processing,
online provider contract (`voice-api`), and the pure C ABI (`voice-ffi`) live
here. Non-public online providers remain in a separate private repository.

## Stage 0: Documentation and Governance (completed)

- Private repository with the shared boundary, online provider, platform,
  versioning, and licensing documents.
- Decide repository license and third-party notice policy before making any
  code or artifacts public.
- Keep `sherpa-core` incubating in SayMint and `voice-input-plan.md` in
  RimeFlow; no code migration in this stage.

Exit criteria:

- Both consumer owners agree on the one-way dependency and lock-file model.
- No unresolved ownership/licensing decision blocks a future public release.
- RimeFlow Phase 5a has a concrete online-only spike platform and success
  criteria.

## Stage 1: Offline Core Migration (completed)

Trigger: RimeFlow starts Phase 5 offline work, or a second real consumer needs
the core as a versioned artifact.

- [x] Move the offline core into `crates/voice-offline` with provenance noted.
- Keep `itn` optional and keep model paths explicit.
- [x] Add Cargo workspace/tests and verify the migrated crate.
- [x] Publish the first immutable source tag (`v0.1.0`) and consumer pins
  (SayMint helper and RimeFlow WAV probe).
- Keep platform helper/UI/download logic in consumer repositories.

Exit criteria:

- [x] At least two consumers build against the same pinned core artifact.
- A model-file replacement/recreate-instance test and ITN-off build pass.
- No SayMint/Tauri/UI dependency appears in the core dependency graph.

## Stage 2: Online Provider Contract (completed for public contract)

- Publish the thin `voice-api` provider/session contract and conformance
  fixtures.
- [x] Add `crates/voice-api` with provider/session traits, capability and error
  types, event ordering, and `SessionGuard`; unit tests cover stale sessions,
  cancellation, duplicate finals, and error classification.
- Keep formal API/relay providers and compatibility providers separate.
- Feature-gate optional providers so consumers can build only what they ship.

Exit criteria:

- One consumer runs an online spike using the contract with no offline runtime
  packaged.
- Partial/final ordering, cancellation, timeout, reconnect, and stale-session
  tests pass.
- Compatibility protocol code and secrets are not in the public shared crate.

## Stage 3: Native Bindings and Mobile (in progress)

- [x] Add pure C ABI bindings (`crates/voice-ffi` and `include/voice_core.h`)
  covering version, PCM constants, transcript cleanup, and SHA-256 validation
  without pulling in `voice-offline` or network dependencies.
- [ ] Add JNI wrappers and validate Android ABI packaging, dynamic-feature /
  split-delivery options, memory, cold start, battery, and process-death
  recovery.
- Publish per-target checksums and a compatibility matrix.

Exit criteria:

- A real Android or desktop input method builds from a pinned artifact.
- Online-only builds remain free of the offline runtime and model weights.
- Offline-enabled builds package native code legally and verify downloaded
  model data integrity.

## Stage 4: Public Release Review (completed for current scope)

- [x] Root `LICENSE` (Apache-2.0) and `THIRD_PARTY_NOTICES.md` published.
- [x] Current public docs sanitized to remove specific consumer provider names,
  credential fields, and private protocol details.
- [x] `voice-artifacts` updated with signed runtime `2.0.4-4` (`asr.offline.qwen3`
  capable) alongside `2.0.4-3` archives for rollback.
- [ ] Complete external legal review if historical commits are ever rewritten,
  and finish GPL-3.0 client distribution review before bundling any offline
  runtime or optional private library directly in a GPL-3.0 APK.
