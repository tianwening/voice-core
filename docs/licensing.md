# Licensing

Status: **decision pending**. This repository is private and no public license
has been granted yet. Do not copy or redistribute its contents outside the
authorized projects until a license is selected and recorded here.

## Current Facts

- SayMint's repository currently has no LICENSE file; default copyright rules
  apply to its original code.
- RimeFlow's main repository is Apache-2.0; its client forks retain their
  upstream licenses, including GPL-3.0 for Trime.
- The offline core depends on `sherpa-onnx` and `wetext-rs` (Apache-2.0); the
  model/runtime assets have their own upstream licenses and notices that must
  be reproduced in distributions.

## Recommended Direction

If this repository is eventually made public, use Apache-2.0 for original
`voice-core` code, matching the upstream dependencies and RimeFlow's main
repository. Before making that decision:

1. Confirm ownership of code migrated from SayMint and any contributor
   copyright.
2. Audit every dependency, model weight, FST file, and third-party notice.
3. Add a root `LICENSE`, `THIRD_PARTY_NOTICES.md`, and any required model
   attribution/source offer files.
4. Confirm that a GPL-3.0 client may integrate the chosen artifact under its
   distribution model and that no compatibility-protocol restrictions apply.

## Compatibility Providers

The reverse-engineered/compatibility online provider implementations are
treated separately from the core:

- Do not publish embedded application credentials, protocol signature
  constants, device-registration logic, or derived private protocol details
  without a legal and security review.
- Keep them in a private or optional distribution that is not required to
  build the public core.
- Document clearly that they are not official third-party APIs and that the
  provider terms may restrict redistribution/use.

## Checklist Before Publishing

- [ ] License selected and root `LICENSE` added.
- [ ] Third-party notices and model licenses collected.
- [ ] No secrets, device identities, audio, or user data in history.
- [ ] Compatibility provider code separated and reviewed.
- [ ] Consumer lock files reference immutable artifacts and correct notices.
