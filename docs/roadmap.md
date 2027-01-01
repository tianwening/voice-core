# Roadmap

Status: planning document. Dates are intentionally absent; progress depends on
the first real second consumer.

## Stage 0: Documentation and Governance (current)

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

## Stage 1: Offline Core Migration (in progress)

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

## Stage 2: Online Provider Contract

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

## Stage 3: Native Bindings and Mobile

- Add C ABI / JNI bindings in `crates/voice-ffi` after the Rust API is stable.
- Validate Android ABI packaging, dynamic-feature/split-delivery options,
  memory, cold start, battery, and process-death recovery.
- Publish per-target checksums and a compatibility matrix.

Exit criteria:

- A real Android or desktop input method builds from a pinned artifact.
- Online-only builds remain free of the offline runtime and model weights.
- Offline-enabled builds package native code legally and verify downloaded
  model data integrity.

## Stage 4: Public Release Review

- Finalize LICENSE and THIRD_PARTY_NOTICES.
- Sanitize docs and history; remove embedded protocol credentials and private
  consumer details if they are not meant to be public.
- Make the repository public only after the API, license, and consumer
  compatibility policy are ready.
