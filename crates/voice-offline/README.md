# voice-offline

Pure in-process offline speech inference core shared by RimeFlow and SayMint.
It was migrated from SayMint's `crates/sherpa-core` on 2027-01-01.

## Boundary

- Explicit model and resource paths only.
- No network, downloads, signature verification, model installation, settings,
  UI, IPC, microphone capture, or input-method state.
- Optional `itn` feature for Chinese inverse text normalization. Disabled
  builds do not compile `wetext-rs` and report ITN as unavailable.

The public API is `VoiceCore`: ASR prewarm/open/feed/finish/close/offline
decode, punctuation, voiceprint embedding, speaker diarization, and optional
ITN.

Model weights are not stored in this repository. Consumers pass the extracted
model directory explicitly and recreate `VoiceCore` after replacing files at
the same path.
