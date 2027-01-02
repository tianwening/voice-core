# Architecture and Boundaries

Status: 2027-01-02 implementation baseline. The offline core, protocol,
runtime, distribution contracts, online provider contract, transcript cleanup,
and ordered post-processing are implemented here; platform adapters and
concrete online transports remain in consumer repositories.

## Product Shape

Voice input is designed as **online-first with optional offline packs**:

- Online voice needs only lightweight audio capture, transport, provider
  protocol, and UI integration. Model weights stay on a server.
- Offline voice is an explicitly downloaded optional capability. It is never
  bundled into a main app package.
- Both forms expose the same session semantics to the input method, but their
  implementations remain independent behind that boundary.

## Layers

| Layer | Owns | Must not own |
| --- | --- | --- |
| Input method UI / platform adapter | voice button, push-to-talk, microphone permission, resampling, candidate display, commit/undo, focus and secure-field protection | ASR protocol, model loading, cloud credentials |
| Online voice client | provider registration/selection, streaming transport, Opus/PCM encoding, retry/timeout, partial/final events | offline model runtime, input method state |
| Online provider implementation | one provider's protocol, authentication, frame parsing and response decoding | keyboard internals, blocking the input path |
| Online provider contract (`voice-api`) | provider/session traits, capability and error types, event ordering, session event guard | network transport, provider credentials, keyboard state |
| Distribution contracts (`voice-distribution`) | manifest shapes, schema/API checks, model descriptors, SHA-256 and archive-path validation | network, signing, installation, UI, platform policy |
| Offline voice core (`voice-offline` / `sherpa-core`) | model loading/cache, streaming and offline ASR, punctuation, voiceprint, speaker diarization, optional Chinese ITN | network, download, manifest/signature verification, settings, UI, data directory |
| Transcript post-processing (`voice-text`) | stripping model control tags, normalizing mixed CJK/Latin spacing, and ordering optional punctuation/polish stages with fallback | concrete punctuation/AI models, network policy, input method state |
| Offline runtime manager (consumer side) | runtime/model download, checksums, signature verification, atomic switch/rollback, prewarm policy | inference implementation |
| Native binding (`voice-ffi`) | C ABI / JNI handle lifecycle, thread safety, event/error mapping | provider-specific policy, input method UI |

## Offline Core Contract

The migrated `voice-offline` crate follows this boundary:

- `VoiceCore::with_itn_dir(...)` receives explicit resource locations; the
  core does not read environment variables, data directories, or executable
  siblings to locate models.
- ASR session methods: prewarm, open, feed, finish, close, offline decode.
- Punctuation, voiceprint embedding, speaker diarization, and ITN are separate
  explicit calls. Applying ITN to text is the consumer's decision.
- Model/session caches are owned by one core instance. Replacing model files
  at the same path requires the adapter to recreate the instance.
- The optional `itn` feature can be disabled to build an ASR-only library.
- Serialization and IPC are not part of the core. Desktop stdio framing and
  future JNI/C ABI adapters live outside the core crate.

Hard rules:

- No Tauri, SayMint application, RimeFlow, input method UI, or settings
  dependencies.
- No network, download, unpack, signature verification, or version comparison.
- No global mutable model cache shared across unrelated instances unless a
  future API explicitly defines lifecycle and invalidation.
- Errors include actionable context but never include raw audio, recognized
  text, credentials, or device identifiers.

## Online Provider Contract

The online side is intentionally separate from the offline core:

- The platform adapter starts a session and sends 16 kHz mono PCM frames.
- A provider returns session-scoped `Partial(text)`, `Final(text)`,
  `Error(code, message)`, and `Closed` events.
- The adapter applies session tokens/generation checks so stale results cannot
  overwrite a new session or a different input field.
- Provider capability metadata declares streaming partials, punctuation,
  language, maximum duration, and whether authentication is required.
- Cancellation and focus loss must invalidate in-flight work.

`voice-api` defines `VoiceProvider`, `ProviderSession`, `ProviderEvent`,
capabilities, stable error codes, and `SessionGuard`. Concrete provider
implementations may live in different repositories or be compiled optionally.

## Transport and Packaging Boundaries

- Offline desktop runtimes may be separate helper binaries so crashes or
  memory spikes do not take down the input method or main app.
- Android online mode should avoid bringing native inference libraries. An
  offline-enabled Android build must package its JNI `.so` inside the APK/AAB
  or a dynamic feature; Android 10+ cannot execute libraries downloaded into
  writable app storage. Model weights, being data, may be downloaded later.
- Runtime/model release signing and manifests stay in the consumer's release
  tooling until a neutral shared release pipeline is explicitly agreed.
- Model files are not source repositories. Keep one model manifest/latest
  release channel, not per-consumer copies.

## Current Incubation Status

| Piece | Location | State |
| --- | --- | --- |
| Offline core | `voice-core` `crates/voice-offline` | `v0.4.0`; migrated from SayMint `crates/sherpa-core`; workspace tests and ITN-off build pass |
| Distribution contracts | `voice-core` `crates/voice-distribution` | `v0.4.0`; runtime/model manifests, model descriptors, checksums, and archive-path validation implemented |
| Transcript post-processing | `voice-core` `crates/voice-text` | `v0.4.0`; pure cleanup plus ordered punctuation/polish pipeline with failure fallback; concrete models stay separate |
| Online provider contract | `voice-core` `crates/voice-api` | `v0.4.0`; provider/session traits, event types, stable errors, and `SessionGuard` implemented; no network transport yet |
| Desktop helper shell | `voice-core` `crates/voice-runtime` + SayMint `crates/sherpa-helper` thin wrapper | Shared helper state machine, idle lifecycle, Qwen3 capability, and `voice-helper` binary implemented; SayMint keeps its runtime artifact filename through a thin wrapper |
| Desktop IPC protocol | `voice-core` `crates/voice-protocol` + SayMint `crates/sherpa-proto` compatibility facade | Shared frame format/client moved; API version remains 1 |
| Online providers | Separate private repository (outside `voice-core`) | Kept outside this public repository; `voice-core` exposes only the `voice-api` contract |
| RimeFlow integration | RimeFlow `packages/voice-poc` + macOS client | WAV probe and macOS Debug pipeline verified on arm64 without opening a microphone; signed synthetic package install/uninstall and real model-manifest signature verified; real microphone, Windows, and Android integration remain unverified |
