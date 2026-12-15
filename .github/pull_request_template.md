## Summary

<!-- Describe what changed and why. -->

## Related Issue

<!-- Closes #123 -->

## Checklist

- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --workspace --all-targets --all-features -- -D warnings` passes
- [ ] `cargo test --workspace` passes
- [ ] `cargo deny check` passes
- [ ] Any OS-specific code (`#[cfg(target_os = "...")]`) is isolated in `podpane-platform`
- [ ] No hardcoded mock data or raw secrets added
