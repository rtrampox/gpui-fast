# Local GPUI Fast consumer bridge

This package keeps the published `gpui-fast` 0.1.19 package identity while
compiling `../../crates/gpui/src/gpui.rs`. The source workspace calls that crate
`gpui`, so pointing a consumer patch directly at `crates/gpui` does not replace
its crates.io dependency. Peer crates stay at their published versions to avoid
duplicate GPUI and scheduler types. The consumer can retain its platform patches.

For a sibling consumer checkout, add this to its root manifest:

```toml
[patch.crates-io]
gpui-fast = { path = "../gpui-fast/compat/gpui-fast-local" }
```

After pushing this branch to a fork, the patch can instead use its Git URL and
commit revision; Cargo locates this package in the Git repository. This bridge
is not publishable to crates.io because its library source is outside its package.

The `scaled(element, factor)` API scales GPUI-drawn descendants uniformly around
their center without resizing their layout allocation. Factors must be positive
and finite. Native child windows are separate surfaces and are not transformed.

Run the contract tests from this directory with:

```powershell
cargo +stable test --features test-support --test subtree_scale
```

To exercise these tests against a consumer's exact locked dependency graph, add
a temporary integration test target in that consumer pointing at
`compat/gpui-fast-local/tests/subtree_scale.rs`, then run it there. Remove that
target before switching the consumer to a Git dependency.
