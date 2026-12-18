use super::*;

/// The hosted proof creates a disposable encrypted Tauri CLI 2.13.1 key and
/// exercises the PRODUCTION adapter, materialization, real signer CLI,
/// and signature verification against the disposable public root.
/// It never accesses the protected production root or any real credentials.
#[test]
#[ignore = "requires pinned Tauri CLI and Bun on the hosted Windows proof runner"]
fn hosted_disposable_tauri_private_key_roundtrip_through_adapter() {
    use std::ffi::OsStr;

    let root = crate::repo::root();
    verify_tauri_cli(&root).expect("installed Tauri CLI matches the desktop package pin");
    let runner_temp =
        PathBuf::from(env::var_os("RUNNER_TEMP").expect("hosted runner temp is required"));
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let directory = runner_temp.join(format!(
        "sky-v4-signer-adapter-proof-{}-{unique}",
        std::process::id()
    ));
    fs::create_dir(&directory).expect("create isolated disposable test directory");
    let test_key_path = directory.join("disposable.key");
    let _cleanup = TemporarySigningKey {
        directory: directory.clone(),
        path: test_key_path.clone(),
    };

    const TEST_PASSWORD: &str = "throwaway-hosted-adapter-only";
    const TEST_VERSION: &str = "4.3.0";
    let desktop = root.join("apps/desktop");
    let cli_script = desktop.join("node_modules/@tauri-apps/cli/tauri.js");
    let generation = process::capture_owned_timeout_runtime_only(
        OsStr::new("bun"),
        &[
            cli_script.to_string_lossy().into_owned(),
            "signer".to_owned(),
            "generate".to_owned(),
            "--ci".to_owned(),
            "--password".to_owned(),
            TEST_PASSWORD.to_owned(),
            "--write-keys".to_owned(),
            test_key_path.to_string_lossy().into_owned(),
        ],
        &desktop,
        &[],
        Duration::from_secs(120),
    )
    .expect("execute disposable Tauri key generation");
    assert!(
        generation.status.success(),
        "disposable Tauri key generation failed"
    );

    let original = Zeroizing::new(
        fs::read_to_string(&test_key_path).expect("read Tauri-generated disposable key file"),
    );
    let generation_logs = format!(
        "{}{}",
        String::from_utf8_lossy(&generation.stdout),
        String::from_utf8_lossy(&generation.stderr)
    );
    assert!(
        !generation_logs.contains(TEST_PASSWORD) && !generation_logs.contains(original.as_str()),
        "key generation must not log the passphrase or encrypted private key"
    );
    let secrets = SigningSecrets::from_values(original.to_string(), TEST_PASSWORD.to_owned())
        .expect("production adapter accepts generated Tauri secret envelope");
    assert!(
        original.trim_end_matches(['\r', '\n']) == secrets.private_key.as_str(),
        "adapter must preserve Tauri's canonical encoded key file"
    );

    let decoded = Zeroizing::new(
        STANDARD
            .decode(original.trim_end_matches(['\r', '\n']))
            .expect("decode disposable outer Base64 layer"),
    );
    let inner = std::str::from_utf8(&decoded).expect("generated key inner text is UTF-8");
    assert!(
        inner.lines().next() == Some(TAURI_RSIGN_HEADER),
        "pinned Tauri private key must have rsign encrypted header"
    );
    let encrypted_payload = inner
        .lines()
        .nth(1)
        .and_then(|line| STANDARD.decode(line).ok())
        .expect("generated encrypted key payload is valid Base64");
    assert_eq!(
        encrypted_payload.len(),
        158,
        "Tauri CLI 2.13.1 encrypted payload format must remain compatible with the strict adapter"
    );
    let from_raw = SigningSecrets::from_values(inner.to_owned(), TEST_PASSWORD.to_owned())
        .expect("inner raw text is normalized into the canonical Tauri envelope");
    assert!(
        from_raw.private_key == secrets.private_key,
        "both transports must materialize identical encoded bytes"
    );

    let temporary_key =
        materialize_key(&secrets, "9876543210", 1).expect("materialize under runner temp");
    assert!(
        fs::read_to_string(&temporary_key.path).expect("read isolated materialized test key")
            == secrets.private_key.as_str(),
        "temporary key file must contain outer Base64 for the Tauri CLI"
    );

    let installer = directory.join(crate::release_metadata::canonical_installer_name(
        TEST_VERSION,
    ));
    fs::write(
        &installer,
        b"MZ disposable Tauri signing adapter proof fixture",
    )
    .expect("create disposable signing fixture");
    let sign_disposable = |artifact: &Path, password: &str| {
        process::capture_owned_timeout_runtime_only(
            OsStr::new("bun"),
            &[
                cli_script.to_string_lossy().into_owned(),
                "signer".to_owned(),
                "sign".to_owned(),
                "--private-key-path".to_owned(),
                temporary_key.path.to_string_lossy().into_owned(),
                "--app-version".to_owned(),
                TEST_VERSION.to_owned(),
                artifact.to_string_lossy().into_owned(),
            ],
            &desktop,
            &[
                (
                    "TAURI_SIGNING_PRIVATE_KEY_PATH".to_owned(),
                    temporary_key.path.to_string_lossy().into_owned(),
                ),
                (
                    "TAURI_SIGNING_PRIVATE_KEY_PASSWORD".to_owned(),
                    password.to_owned(),
                ),
            ],
            Duration::from_secs(120),
        )
    };
    let source_digest_before_signing = hash::sha256(&installer).expect("hash exact fixture bytes");
    let signed =
        sign_disposable(&installer, TEST_PASSWORD).expect("execute disposable Tauri signer");
    assert!(
        signed.status.success(),
        "real Tauri signing rejected normalized test key"
    );
    assert_eq!(
        hash::sha256(&installer).expect("hash fixture after signing"),
        source_digest_before_signing,
        "Tauri signing must preserve the original artifact bytes"
    );
    let signing_logs = format!(
        "{}{}",
        String::from_utf8_lossy(&signed.stdout),
        String::from_utf8_lossy(&signed.stderr)
    );
    assert!(
        !signing_logs.contains(TEST_PASSWORD)
            && !signing_logs.contains(original.as_str())
            && !signing_logs.contains(inner),
        "signer output must not disclose the passphrase or encrypted private key"
    );

    for (label, password) in [
        ("missing-passphrase", ""),
        ("wrong-passphrase", "invalid-test-passphrase"),
    ] {
        let failure_directory = directory.join(label);
        fs::create_dir(&failure_directory).expect("create passphrase-negative fixture directory");
        let failure_artifact = failure_directory.join(
            crate::release_metadata::canonical_installer_name(TEST_VERSION),
        );
        fs::write(
            &failure_artifact,
            b"MZ disposable passphrase-negative fixture",
        )
        .expect("write passphrase-negative fixture");
        let failed_signing = sign_disposable(&failure_artifact, password)
            .expect("run Tauri signer with invalid disposable passphrase");
        assert!(
            !failed_signing.status.success(),
            "Tauri signer must reject {label}"
        );
        assert!(
            !PathBuf::from(format!("{}.sig", failure_artifact.display())).exists(),
            "Tauri signer must not leave a signature for {label}"
        );
        let failure_logs = format!(
            "{}{}",
            String::from_utf8_lossy(&failed_signing.stdout),
            String::from_utf8_lossy(&failed_signing.stderr)
        );
        assert!(
            !failure_logs.contains(TEST_PASSWORD)
                && !failure_logs.contains(original.as_str())
                && !failure_logs.contains(inner),
            "Tauri signer must not disclose test key material after {label}"
        );
    }

    let signature = PathBuf::from(format!("{}.sig", installer.display()));
    let public_key = PathBuf::from(format!("{}.pub", test_key_path.display()));
    let source_sha = crate::repo::git_head(&root, true).expect("exact proof source SHA");
    let installer_sha = hash::sha256(&installer).expect("hash exact disposable fixture");
    updater_trust::verify_test_updater_signature(
        &installer,
        &signature,
        &public_key,
        TEST_VERSION,
        &installer_sha,
        &source_sha,
        None,
    )
    .expect("verify disposable signature and version with independent disposable root");

    let wrong_test_key_path = directory.join("wrong-disposable.key");
    let wrong_key_generation = process::capture_owned_timeout_runtime_only(
        OsStr::new("bun"),
        &[
            cli_script.to_string_lossy().into_owned(),
            "signer".to_owned(),
            "generate".to_owned(),
            "--ci".to_owned(),
            "--password".to_owned(),
            TEST_PASSWORD.to_owned(),
            "--write-keys".to_owned(),
            wrong_test_key_path.to_string_lossy().into_owned(),
        ],
        &desktop,
        &[],
        Duration::from_secs(120),
    )
    .expect("generate second independent disposable key");
    assert!(
        wrong_key_generation.status.success(),
        "second disposable Tauri key generation failed"
    );
    let wrong_key = Zeroizing::new(
        fs::read_to_string(&wrong_test_key_path).expect("read second disposable Tauri key"),
    );
    let wrong_generation_logs = format!(
        "{}{}",
        String::from_utf8_lossy(&wrong_key_generation.stdout),
        String::from_utf8_lossy(&wrong_key_generation.stderr)
    );
    assert!(
        !wrong_generation_logs.contains(TEST_PASSWORD)
            && !wrong_generation_logs.contains(wrong_key.as_str()),
        "second key generation must not log the passphrase or encrypted private key"
    );
    let wrong_public_key = PathBuf::from(format!("{}.pub", wrong_test_key_path.display()));
    assert!(
        updater_trust::verify_test_updater_signature(
            &installer,
            &signature,
            &wrong_public_key,
            TEST_VERSION,
            &installer_sha,
            &source_sha,
            None,
        )
        .is_err(),
        "a different disposable public key must not verify the signature"
    );

    let mut altered_bytes = fs::read(&installer).expect("read signed disposable fixture");
    altered_bytes.push(b'!');
    fs::write(&installer, altered_bytes).expect("alter disposable signed fixture");
    let altered_sha = hash::sha256(&installer).expect("hash altered disposable fixture");
    assert!(
        updater_trust::verify_test_updater_signature(
            &installer,
            &signature,
            &public_key,
            TEST_VERSION,
            &altered_sha,
            &source_sha,
            None,
        )
        .is_err(),
        "signature verification must reject altered artifact bytes"
    );
}
