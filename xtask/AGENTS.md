# Xtask Verification Guidance

- Run xtask with the pinned Rust toolchain that Rustup selects from the
  repository's `rust-toolchain.toml`. Preserve exact child executable,
  argv, working directory, exit status, timeout, and output semantics.
- Keep `cargo xtask qualification` help aligned with
  `docs/playback-verification.md`: public lifecycle and validator flags are
  exact; the lifecycle producer's locked offline Cargo invocation is internal.
- Choose pinned local verification that covers the changed code. Use the
  `all` group when the complete local static, Rust, and desktop scope is
  relevant; it does not replace hosted platform or release lanes.
- Test live behavior with independent positive, negative, and union cases
  where they add coverage. When retiring a mechanism, remove its callers,
  fixtures, and name-only guards; retain tests for behavior that still has a
  supported caller or safety obligation. Accept only complete, explicitly
  supported tool banners and versions.
- Keep generation separate from verification, retain safety-critical checks,
  and do not replace a needed behavioral guard with a spelling-only or
  substring match.
- Preserve feature coverage, explicit skip/failure state, bounded owned
  subprocess cleanup, and the repository's security and release boundaries.
- Do not add a generalized runner or policy framework without a separate
  architecture decision.
