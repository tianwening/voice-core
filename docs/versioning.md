# Versioning and Cross-Repository Workflow

Status: proposed collaboration contract. It should be adopted before the
first artifact is published from this repository.

## Repository Roles

- **voice-core** is the upstream repository for shared contracts, offline
  runtime code, and native FFI/JNI artifacts.
- **SayMint** and **RimeFlow** are consumers with independent release cycles,
  UI, settings, platform adapters, and application version numbers.
- Model weights and compiled runtime artifacts are published to their
  dedicated release channels, not committed into source repositories.

Dependency direction is one-way:

```text
voice-core (source + immutable artifacts)
    ├── SayMint (pinned version + checksum)
    └── RimeFlow (pinned version + checksum)
```

Consumers never import relative source paths from this repository or from
each other.

## Consumer Lock File

Each consumer records the exact voice dependency it was built and tested with.
An illustrative `voice.lock.json`:

```json
{
  "voiceApi": "0.1.0",
  "source": "https://github.com/tianwening/voice-core",
  "sourceTag": "v0.1.0",
  "runtimeVersion": "2.0.4-2",
  "artifacts": {
    "macos-arm64": { "sha256": "..." },
    "android-arm64": { "sha256": "..." },
    "windows-x64": { "sha256": "..." }
  },
  "modelManifestSchema": 1
}
```

Rules:

- Builds use a tag/commit and checksum, never a floating `latest`.
- The lock file has one version per target ABI where artifacts differ.
- Updating a consumer is an explicit commit; automatic upgrades only happen
  through the consumer's own release/testing policy.
- Runtime and model versions are recorded separately from the voice API
  version.

## Developing a Shared Change

1. Open one RFC/issue in `voice-core` describing the capability, affected
   consumers, compatibility risk, and proposed API/event changes.
2. Add or update the contract and contract tests in `voice-core` first.
3. Tag a pre-release such as `v0.2.0-rc.1` and publish immutable artifacts with
   checksums (or a clearly identified pre-release build for integration).
4. In SayMint and RimeFlow, create separate branches and pin the same
   pre-release artifact in each lock file.
5. Implement platform adapters in parallel. If a missing capability is
   generic, change `voice-core`; do not fork the contract in either consumer.
6. Run contract tests plus each consumer's platform smoke tests. If either
   consumer fails, fix the shared contract or keep both pinned to the previous
   version.
7. Tag the final version, publish artifacts, update consumer lock files, and
   release each application independently.

## Compatibility Rules

- Use semantic versioning for the shared API/artifact contract.
- Additive optional fields/events may be a minor version; consumers must
  ignore unknown optional fields safely.
- Removing or changing required semantics increments the `apiVersion` and
  requires a deprecation/migration window for existing consumers.
- Keep at least the previous compatible API available for one migration
  cycle; do not require SayMint and RimeFlow to upgrade on the same day.
- Runtime manifests may declare minimum/maximum compatible API versions.
- Model manifests have their own schema version and do not force a voice API
  bump by themselves.

## Release Boundaries

| Thing | Versioned by | Release channel |
| --- | --- | --- |
| Provider/API contract | `voiceApi` / source tag | `voice-core` source tag |
| Desktop runtime binary | runtime version | existing/shared runtime release |
| Offline model pack | model version + manifest | dedicated model release |
| SayMint app | app version | SayMint release |
| RimeFlow clients | per-client version | RimeFlow release |

Do not publish a separate copy of the same runtime/model release for each
consumer. Consumers pin the same immutable artifact or a documented
compatible version.

## Branch and Review Conventions

- Keep `main` releasable; do not write experimental compatibility protocol
  details on `main` before review.
- Use focused branches such as `feat/voice-api-session`, `fix/android-jni`,
  or `docs/versioning`.
- Link consumer PRs to the shared RFC/issue and note the pre-release tag.
- Record test results and verification scope in the PR; unrun platform tests
  must be called out explicitly.
