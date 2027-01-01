# Online Providers

Status: the provider contract is implemented in `crates/voice-api`; no network
transport or concrete provider implementation has been moved into this
repository.

## Why Online First

Online voice recognition keeps the client small: the models and inference
hardware stay on the server. An input method still needs audio capture,
resampling, encoding, transport, protocol parsing, error handling, and UI
state, but it does not need ONNX Runtime, sherpa-onnx, model weights, or
platform JNI bindings.

Exact package-size impact must be measured with a release build for each
target. The expected order of magnitude is small relative to an offline
runtime plus model pack, but this document does not promise a byte count.

## Provider Interface

The Rust contract lives in `crates/voice-api`:

- `VoiceProvider` exposes capabilities and starts a `ProviderSession` with an
  `EventSink`.
- `ProviderSession` accepts `&[f32]` PCM, requests finish, or cancels.
- `ProviderEvent` carries `Partial`, `Final`, `Error`, and `Closed` events with
  a session identifier.
- `SessionGuard` accepts only the active session id, rejects events after
  final/cancel/close, and prevents a late result from committing to a new
  input target.
- `ProviderErrorCode` provides stable local codes and retry classification;
  raw provider protocol responses stay inside the adapter.

All providers should expose the same high-level streaming lifecycle:

```text
start(options) -> session
feed(session, pcm_frame)
finish(session) -> final event
cancel(session)

events:
  Partial { session_id, text }
  Final   { session_id, text }
  Error   { session_id, code, message }
  Closed  { session_id }
```

Rules:

- PCM is 16 kHz mono; the adapter resamples before `feed`.
- Providers may encode Opus or send PCM internally; the interface carries
  decoded audio frames, not provider-specific packets.
- Every result carries a session identifier/generation. Late results after
  cancel or focus change must be dropped.
- Provider-specific errors map to stable local error codes and human-readable
  messages; raw protocol responses are not shown to users.
- Partial results may revise earlier text. The UI renders only the latest
  state for the active session.
- Provider capabilities are declared explicitly rather than inferred from
  the provider name.

## Two Kinds of Providers

### Compatibility providers

SayMint currently has direct client implementations for several consumer
input-method services (including Doubao, WeType, Qwen, Baidu, and iFlytek-style
protocols). From a user's perspective they often need no API key: the client
registers a device identity or uses an application-level identifier/signature
embedded in the code.

They are **not stable public developer APIs**:

- Endpoints, protocol versions, and client credentials can change or be
  revoked.
- Some implementations reproduce consumer-client protocols with built-in
  application credentials and synthetic device registration.
- Availability and terms of use are controlled by the third-party service,
  not by this project.

Therefore:

- Keep compatibility implementations separate from the public shared core.
- Treat them as experimental/optional providers with independent feature
  flags and clear failure reporting.
- Do not publish embedded protocol keys, signature constants, device IDs, or
  reverse-engineered implementation details in public docs or release
  artifacts without review.
- Do not make compatibility providers the only long-term path.

### Formal providers

Formal providers use an official API, a user-supplied API key, a short-lived
token, or a server-side relay:

- The client never embeds a long-lived service secret.
- User-supplied keys remain local and are redacted from logs and crash
  reports.
- A relay issues short-lived, scoped tokens and enforces quota/rate limits.
- Official error/status semantics are mapped to local provider errors.

The public repository can define the provider interface and formal provider
adapters. Compatibility adapters require a separate licensing/security review.

## Privacy and Safety

- Capture only while the user is explicitly holding/tapping the voice button;
  no background or continuous listening.
- Show whether the current recognition is online or local. Do not present an
  online upload as local processing.
- Disable voice input in secure/password fields and when the input context
  cannot be confirmed.
- Stop capture and invalidate the session when focus changes, the keyboard
  disappears, the app backgrounds, or permission is revoked.
- Never log raw audio, recognized text, credentials, device identifiers, or
  request bodies.
- Do not send audio unless the user has explicitly activated the voice
  button; do not reuse a session across unrelated input fields.

## Reliability and Cost

- Use bounded connection/read/write timeouts and exponential backoff; never
  retry an utterance in a tight loop.
- Serialize or cap concurrent sessions per input method process.
- Prefer warm-connection reuse only when it does not keep a session alive
  across user-visible privacy boundaries.
- Track first-partial and final latency (P50/P95), not just success rate.
- Set quotas/rate limits for any shared relay; online ASR has marginal cost
  per audio minute.
- Treat offline/network errors as recoverable UI states with a clear switch to
  another provider or local mode.

## Testing

At minimum, provider tests must cover:

- partial/final ordering and revision semantics;
- cancel and focus-change races with late responses;
- deadline, disconnect, reconnect, and malformed response handling;
- no stale session result commits to a new field;
- secret/device-id redaction from errors and logs;
- optional feature flags compiling out unused providers;
- one live smoke test per enabled provider, with credentials supplied only
  through a secure local environment.
