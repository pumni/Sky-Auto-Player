#[path = "../../build_support/git_metadata.rs"]
mod git_metadata;

fn dirty_worktree() -> bool {
    match std::env::var("SKY_NATIVE_DIRTY_WORKTREE").as_deref() {
        Ok("false") => false,
        Ok("true") => true,
        Ok(_) => true,
        Err(_) => git_metadata::command_output_allow_empty("git", &["status", "--porcelain"])
            .map(|status| !status.is_empty())
            .unwrap_or(true),
    }
}

fn main() {
    git_metadata::emit_git_metadata_rerun_if_changed("../../build_support/git_metadata.rs");
    println!("cargo:rerun-if-env-changed=SKY_CI_SOURCE_SHA");
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    println!("cargo:rerun-if-env-changed=SKY_NATIVE_BUILD_COMMIT");
    println!("cargo:rerun-if-env-changed=SKY_NATIVE_DIRTY_WORKTREE");
    println!("cargo:rerun-if-env-changed=SKY_NATIVE_SOURCE_FINGERPRINT");

    let head = std::env::var("SKY_CI_SOURCE_SHA")
        .ok()
        .or_else(|| std::env::var("GITHUB_SHA").ok())
        .or_else(|| std::env::var("SKY_NATIVE_BUILD_COMMIT").ok())
        .or_else(|| git_metadata::command_output("git", &["rev-parse", "--verify", "HEAD"]))
        .unwrap_or_else(|| "unknown".to_string());
    let dirty = dirty_worktree();
    let build_commit = if dirty && !head.ends_with("-dirty") {
        format!("{head}-dirty")
    } else {
        head
    };
    // Bind provenance to the compiler Cargo selected. Falling back to `rustc`
    // from `PATH` would report a compiler that may not be the one used, so an
    // unavailable `RUSTC` yields `unknown` instead of a guessed version.
    let rustc_version = std::env::var("RUSTC")
        .map_err(|_| "Cargo did not supply RUSTC for the selected toolchain".to_string())
        .and_then(|rustc_program| {
            git_metadata::command_output(&rustc_program, &["--version"])
                .ok_or_else(|| format!("failed to read --version from RUSTC={rustc_program}"))
        })
        .unwrap_or_else(|error| {
            println!("cargo:warning=compiler provenance unavailable: {error}");
            "unknown".to_string()
        });
    let source_fingerprint =
        std::env::var("SKY_NATIVE_SOURCE_FINGERPRINT").unwrap_or_else(|_| "unknown".to_string());

    println!("cargo:rustc-env=SKY_NATIVE_BUILD_COMMIT={build_commit}");
    println!("cargo:rustc-env=SKY_NATIVE_DIRTY_WORKTREE={dirty}");
    println!("cargo:rustc-env=SKY_NATIVE_SOURCE_FINGERPRINT={source_fingerprint}");
    println!("cargo:rustc-env=SKY_RUSTC_VERSION={rustc_version}");
}
