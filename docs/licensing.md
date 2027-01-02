# Licensing

Status: **Apache-2.0 selected for original voice-core code** (2027-01-01).
The root `LICENSE` and `THIRD_PARTY_NOTICES.md` cover the migrated
`voice-offline` source and its bundled WeText FST files. Model weights remain
separately licensed release assets and are not stored in this repository.

## Current Facts

- SayMint's repository currently has no LICENSE file; its original code keeps
  its existing ownership terms. The user authorized migrating the offline
  inference core into this Apache-2.0 repository.
- RimeFlow's main repository is Apache-2.0; its client forks retain their
  upstream licenses, including GPL-3.0 for Trime.
- The offline core depends on `sherpa-onnx` and `wetext-rs` (Apache-2.0); the
  model/runtime assets have their own upstream licenses and notices that must
  be reproduced in distributions.

## Selected Direction

Apache-2.0 is used for original `voice-core` code, matching the upstream
dependencies and RimeFlow's main repository. Before publishing future code or
artifacts:

1. Confirm ownership of code migrated from SayMint and any contributor
   copyright.
2. Audit every dependency, model weight, FST file, and third-party notice.
3. Add a root `LICENSE`, `THIRD_PARTY_NOTICES.md`, and any required model
   attribution/source offer files.
4. Confirm that a GPL-3.0 client may integrate the chosen artifact under its
   distribution model and that no compatibility-protocol restrictions apply.

## Optional / Private Providers

Concrete online provider implementations maintained outside this repository are
treated separately from the public core:

- Do not publish provider credentials, signing constants, device-identity
  logic, or private protocol details in this public repository without a legal
  and security review.
- Keep them in a separate private or optional distribution that is not required to
  build the public core.
- Document clearly any third-party API terms or redistribution limits before
  enabling a provider in a public build.

## Checklist Before Publishing

- [x] License selected and root `LICENSE` added.
- [x] `voice-offline` third-party notices and WeText asset licenses collected.
- [ ] Model release licenses and notices collected for each model pack.
- [x] No secrets, device identities, audio, or user data in the migrated source.
- [ ] Compatibility provider code separated and reviewed.
- [ ] Consumer lock files reference immutable artifacts and correct notices.
