# voice-core

Shared voice capability layer for RimeFlow and SayMint.

This repository defines voice provider contracts, hosts the optional offline
ASR runtime, and publishes versioned native bindings. It is not an input
method itself.

## Status

Private incubation, docs-first. No source code has been migrated here yet.
The offline core currently incubates in the SayMint repository as
`crates/sherpa-core`; online provider implementations remain in SayMint until
the first real RimeFlow integration or another second consumer makes the
contract concrete.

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

## Planned Layout

This is a target layout, not an existing workspace:

```text
crates/
  voice-api/        # provider contracts, events, capability and error types
  voice-offline/    # migrated sherpa-core implementation
  voice-ffi/        # C ABI and JNI bindings
  voice-runtime/    # optional desktop helper adapter, when needed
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

This is currently a private incubation repository. No public license has been
granted yet; see [docs/licensing.md](docs/licensing.md). A license and
third-party notices must be finalized before the repository or its artifacts
are made public.
