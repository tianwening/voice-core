# Platform Integration

Status: design guidance for consumer applications. Platform code stays in the
consumer repositories and is not part of the shared core crate.

## Common Audio Contract

- Audio input is 16 kHz, mono, PCM (`i16` or normalized `f32` at the adapter
  boundary). Each consumer owns capture and resampling.
- Lead silence, VAD/endpoint detection, push-to-talk timing, and maximum
  utterance length are adapter policy, not core inference policy.
- Sending audio and receiving partials must not block the keyboard/input event
  loop. Use a dedicated worker/thread, actor, or companion process.
- A voice session has a generation token. Focus loss, cancel, shortcut
  release, secure-field detection, or app backgrounding invalidates it.

## Desktop Input Methods

### macOS / Squirrel (InputMethodKit)

- The input method process owns the voice button, composition/commit logic,
  and secure-input checks.
- Prefer a companion helper for audio recording, online transport, and
  optional offline inference. It isolates network/runtime failures from the
  input method and allows independent updates.
- The input method sends the committed text through the normal insert-text
  path only after validating the active session and target context.
- A separately downloaded helper must be signed/notarized under the same
  release policy as the host app and must handle microphone permission and
  reconnection after restart.
- Online-only installs must not download or launch the offline helper.

### Windows / Weasel (TSF)

- TSF DLLs run inside arbitrary host applications. Do not link heavy offline
  inference or long-lived network logic into the TSF DLL.
- Use a dedicated companion process for recording, online providers, and
  optional offline inference; the TSF side manages composition, focus,
  secure-input checks, and commit through its normal interface.
- Verify behavior across host apps, focus changes, Explorer restarts,
  lock/sleep, and forced process termination.
- A per-session voice token prevents a late provider response from updating a
  different window or input context.

## Android / Trime

### Online-only build

- Implement online capture/transport in Kotlin or a small shared library; do
  not add `sherpa-onnx`/ONNX Runtime JNI libraries to the APK.
- Handle `RECORD_AUDIO` permission, input-method visibility, lock screen,
  backgrounding, and process death without keeping an always-on recorder.
- Keep a single active voice session and cancel it when the keyboard hides or
  the input field changes.

### Offline-capable build

- The native inference library must be packaged in the APK/AAB (or delivered
  through an app bundle dynamic feature). Android 10+ does not allow executing
  libraries downloaded into writable app data.
- Model weights are data and may be downloaded after installation, verified,
  and stored in app-private storage; they are not executable code.
- Decide explicitly whether an offline-capable build is a separate flavor,
  AAB dynamic feature, or a larger APK. Do not silently grow every user's
  online-only package.
- Measure per-ABI package size, cold start, memory pressure, battery use, and
  background kill behavior before enabling offline packs by default.

## Threading and Lifecycle Checklist

- Input path never blocks on DNS, TLS, WebSocket connect, disk model load, or
  model inference.
- At most one or a small bounded number of voice sessions per process.
- A canceled session cannot emit a final result to a new input field.
- Unloading/recreating the offline core drops its model caches; adapters must
  not keep stale handles.
- Android services and desktop input methods must survive or cleanly recover
  from system process termination.
- All platform results include a traceable status: implemented / validated /
  planned / unverified.
