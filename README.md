# voice-core

Shared voice capability layer for RimeFlow and SayMint.

This repository defines voice provider contracts, hosts the optional offline
ASR runtime, and publishes versioned native bindings. It is not an input
method itself.

## Status

Public shared library repository. On 2027-01-01 the offline inference core
previously incubated as SayMint's `crates/sherpa-core` was migrated into
[`crates/voice-offline`](crates/voice-offline), followed by the desktop helper
and framed IPC protocol. Online provider implementations remain in consumer
repositories until a concrete transport is integrated.

`v0.1.0` was pinned by both SayMint's helper and RimeFlow's development WAV
probe. `v0.2.0` adds the shared framed protocol (`voice-protocol`) and the
resident `voice-helper` runtime (`voice-runtime`). `v0.3.0` adds
`voice-distribution` for manifest, integrity, archive-path, and model
descriptor contracts, plus `voice-text` for pure transcript cleanup shared by
consumers. `v0.4.0` adds the `voice-api` online provider contract and session
event guard, ordered transcript post-processing in `voice-text`, helper idle
lifecycle tracking, Qwen3 offline capability reporting, and a release artifact
preflight verifier.

SayMint consumes `v0.4.0` through thin compatibility crates. RimeFlow's WAV
probe pins the same tag and spawns `voice-helper` through `voice-protocol`.
Shared runtime and X-ASR model artifacts are published in the
[`voice-artifacts`](https://github.com/tianwening/voice-core/releases/tag/voice-artifacts)
release; consumers verify the signed manifests, archive signatures, and
SHA-256 digests before installation.

On macOS arm64, the RimeFlow probe verified X-ASR streaming partial output,
offline final output, and session cancellation without opening a microphone or
audio output. The RimeFlow macOS client adds a disabled-by-default voice
setting, signed runtime/model download and rollback, push-to-talk HUD/controller,
and an out-of-process helper pipeline. Its package manager and WAV pipeline
were validated without a real microphone; Windows/Android adapters and
platform release packaging remain unverified.

## Scope

- Shared contracts for online voice providers and streaming session events.
- Shared runtime/model manifest, integrity, model-descriptor, and transcript
  cleanup contracts used by distribution adapters.
- Optional offline voice core: ASR, punctuation, voiceprint, speaker
  diarization, and Chinese ITN.
- Versioned C ABI / JNI bindings and runtime artifact conventions.
- Cross-repository versioning, compatibility, and release boundaries.

Not in scope:

- Input method UI, keyboard layouts, candidate rendering, or input-method
  frameworks.
- Platform microphone permissions, focus handling, and text insertion policy.
- Hosting model weights or consumer application releases.
- Publishing reverse-engineered consumer provider credentials or private
  protocol implementations in a public repository.

## Layout

Current and planned workspace layout:

```text
crates/
  voice-api/         # implemented: online provider contract and session event guard
  voice-distribution/ # implemented: manifest, integrity, archive-path, model contracts
  voice-offline/     # implemented: offline ASR, punctuation, voiceprint, diarization, ITN
  voice-protocol/    # implemented: framed IPC types, process client, PCM helpers
  voice-runtime/     # implemented: resident voice-helper process state machine
  voice-text/        # implemented: transcript cleanup and ordered post-processing
  voice-ffi/        # C ABI and JNI bindings
```

Compatibility providers for specific consumer input-method endpoints should
remain separate, private or optional, until their protocol and licensing
status is reviewed.

## Consumers

- **SayMint**: desktop voice dictation, meeting transcription, voiceprint,
  punctuation, and optional offline runtime.
- **RimeFlow**: Phase 5 online-first voice input, with optional downloadable
  offline packs.

Both consumers pin versioned artifacts with checksums. They do not import
unversioned source paths from this repository or from each other.

## Documents

- [Architecture and boundaries](docs/architecture.md)
- [Online providers](docs/online-providers.md)
- [Platform integration](docs/platform-integration.md)
- [Versioning and cross-repository workflow](docs/versioning.md)
- [Roadmap](docs/roadmap.md)
- [Licensing](docs/licensing.md)

## License

Original `voice-core` source is licensed under Apache-2.0. See
[`LICENSE`](LICENSE), [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md), and
[docs/licensing.md](docs/licensing.md). Model weights and runtime artifacts
have their own licenses and are not stored in this repository.
