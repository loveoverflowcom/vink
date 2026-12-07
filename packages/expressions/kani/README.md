# Kani compatibility surface

Use the `cargo-kani` version pinned in the [development guide](../../../docs/engineering/README.md#kani).
The manifest compiles the production source at `../src/lib.rs` with its own minimum Rust version
and proof dependencies.

Commands, bounds and results vocabulary: [development guide](../../../docs/engineering/README.md#kani).
Do not upgrade the verifier silently; source/compiler compatibility needs a real rerun.
