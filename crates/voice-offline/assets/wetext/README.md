# WeText Chinese ITN model files

`zh/itn/tagger.fst` and `zh/itn/verbalizer.fst` come from the `wetext` 0.1.2 wheel
(upstream WeText / WeTextProcessing, Apache-2.0). They are used by
`wetext-rs` 0.1.2 for Chinese inverse text normalization.

The files are loaded only when the user enables number formatting and the
helper receives an ITN request. See `LICENSE` in this directory for the
upstream license text.
