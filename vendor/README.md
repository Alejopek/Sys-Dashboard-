# Vendored crates

## eframe 0.37.0

A copy of the crates.io release with one patch: a frame that only exists because the pointer moved is not tessellated or presented when the window already shows the same picture. The interface still runs. Everything lives in [`eframe/src/native/unchanged.rs`](eframe/src/native/unchanged.rs), plus the calls marked `SysDash patch` in `wgpu_integration.rs` and `glow_integration.rs`.

`Cargo.toml` selects it with `[patch.crates-io]`, so source builds need nothing else. The tests of the patch run with the ones of SysDash.

**Remove it** once egui ships [emilk/egui#8716](https://github.com/emilk/egui/pull/8716): delete `vendor/`, the `[patch.crates-io]` section and the `unchanged` module in `src/main.rs`. Until then, updating eframe means copying the new release here and applying the patch again. Cargo ignores the patch, with a warning, when the versions differ.
