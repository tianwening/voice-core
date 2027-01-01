# voice-core

Shared voice capability layer for RimeFlow and SayMint.

This repository defines voice provider contracts, hosts the optional offline
ASR runtime, and publishes versioned native bindings. It is not an input
method itself.

## Status

Public shared library repository. On 2027-01-01 the offline inference core
previously incubated as SayMint's `crates/sherpa-core` was migrated into
[`crates/voice-offline`](crates/voice-offline). The desktop helper and IPC
protocol remain in SayMint until RimeFlow's first integration validates the
shared runtime boundary. Online provider implementations remain in SayMint
until the first real RimeFlow integration makes that contract concrete.

`v0.1.0` was pinned by both SayMint's helper and RimeFlow's development WAV
probe. `v0.2.0` adds the shared framed protocol (`voice-protocol`) and the
resident `voice-helper` runtime (`voice-runtime`), so consumers no longer need
to keep separate protocol or helper state-machine implementations.

SayMint now consumes `v0.2.0` through thin compatibility crates, and the
RimeFlow WAV probe spawns `voice-helper` through `voice-protocol`.

On macOS arm64, the RimeFlow probe verified X-ASR streaming partial output,
offline final output, and session cancellation without opening a microphone or
audio output. Production input-method UI, runtime/model download/update, and
platform bindings are not implemented yet.

## Scope

- Shared contracts for online voice providers and streaming session events.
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
  voice-offline/    # implemented: offline ASR, punctuation, voiceprint, diarization, ITN
  voice-protocol/   # implemented: framed IPC types, process client, PCM helpers
  voice-runtime/    # implemented: resident voice-helper process state machine
  voice-api/        # provider contracts, events, capability and error types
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
