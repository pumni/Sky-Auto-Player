# TR3 captured output excerpts

The exact machine summary emitted by the final canonical command is preserved in [TR3-canonical-summary.json](TR3-canonical-summary.json). It records the command result, schema version, coverage, clean source identity, all leaf outcomes, and elapsed milliseconds.

The final run was:

    SKY_DESKTOP_SKIP_BROWSER=0
    node scripts/toolchain-pin.mjs exec -- cargo xtask check all --json-summary
    exit 0
    elapsed 4215061 ms
    source 5fe56c2d61989da1f2183f03d5abe89641b016a3
    tree   1736ba100a0382629063d6b13930753e68c31a79

The first canonical attempt at that source reported:

    engine::tests::modifier_replan::quit_concurrent_with_modifier_timeout_honors_quit
    worker did not reach the real modifier timeout boundary
    crates/sky_player/src/engine/tests/modifier_replan.rs:1231

The exact selector passed in a focused rerun, and the sky_player all-features library suite passed 371/371 at the canonical two-thread setting. The one subsequent full canonical run on the unchanged clean source passed. The workspace-tests leaf duration in that final run was 1,033,353 ms.

These are the excerpts available from the executor output and its structured summary, not a byte-for-byte transcript of every streamed child line. The complete raw stdout/stderr transcript was not separately persisted by the command session; it is not reconstructed here.
