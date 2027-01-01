# Third-Party Notices

`voice-core` itself is licensed under Apache-2.0. Its source and release
artifacts depend on or redistribute the following third-party components:

| Component | License | Copyright / source |
| --- | --- | --- |
| `sherpa-onnx` and its prebuilt ONNX Runtime libraries | Apache-2.0 | k2-fsa / sherpa-onnx contributors，<https://github.com/k2-fsa/sherpa-onnx> |
| `wetext-rs` | Apache-2.0 | wetext-rs contributors |
| WeText / WeTextProcessing Chinese ITN FST files (`assets/wetext/zh/itn/*.fst`) | Apache-2.0 | WeText / WeTextProcessing contributors；许可证与说明随 `crates/voice-offline/assets/wetext/` 保留 |

The Rust crates listed above retain their own copyright and license files in
the Cargo registry sources used to build this project. Binary distributions
must include this notice and the upstream license texts.

Model weights are not part of this source repository. Each model release must
carry its own license, attribution, manifest, and integrity checksum.
