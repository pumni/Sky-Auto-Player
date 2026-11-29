use super::AppPaths;
use std::env;
use std::fs::{self, File};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const CHILD_CASE: &str = "SKY_RESOLVER_TEST_CHILD_CASE";
const RESOLVER_ENV: &[&str] = &[
    CHILD_CASE,
    "SKY_INSTALL_ROOT",
    "SKY_APP_DATA_ROOT",
    "SKY_SONGS_DIR",
    "SKY_DESKTOP_REPOSITORY_ROOT",
    "LOCALAPPDATA",
    "APPDATA",
    "HOME",
];

#[derive(Clone, Copy)]
pub enum ResolverCase {
    RelativeAppData,
    RelativeSongs,
    NestedAppData,
    ExternalAppData,
}

impl ResolverCase {
    fn name(self) -> &'static str {
        match self {
            Self::RelativeAppData => "relative-app-data",
            Self::RelativeSongs => "relative-songs",
            Self::NestedAppData => "nested-app-data",
            Self::ExternalAppData => "external-app-data",
        }
    }

    fn assert_resolution(self) {
        if matches!(self, Self::ExternalAppData) {
            let expected = PathBuf::from(env::var_os("SKY_APP_DATA_ROOT").unwrap());
            let paths = AppPaths::resolve().expect("valid external override must succeed");
            assert_eq!(paths.config_root(), expected.as_path());
            assert_eq!(paths.data_root(), expected.as_path());
            let install = PathBuf::from(env::var_os("SKY_INSTALL_ROOT").unwrap());
            assert!(!paths.config_root().starts_with(&install));
            assert!(paths.assert_clean_boundary().is_ok());
        } else {
            let err = AppPaths::resolve().unwrap_err();
            match self {
                Self::RelativeAppData | Self::RelativeSongs => assert!(
                    err.contains("relative overrides are not permitted")
                        || err.contains("must be absolute"),
                    "unexpected resolver error: {err}"
                ),
                Self::NestedAppData => assert!(
                    err.contains("must not reside inside install root")
                        || err.contains("canonically resolves inside install root"),
                    "unexpected resolver error: {err}"
                ),
                Self::ExternalAppData => unreachable!(),
            }
        }
    }
}

struct ResolverSandbox(PathBuf);

impl ResolverSandbox {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = env::temp_dir().join(format!(
            "sky-resolver-{}-{timestamp}-{sequence}",
            std::process::id()
        ));
        fs::create_dir(&root).expect("create unique resolver sandbox");
        Self(root)
    }
}

impl Drop for ResolverSandbox {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!(
                "could not remove resolver sandbox {}: {error}",
                self.0.display()
            );
        }
    }
}

pub fn run_resolver_cases(selector: &str, cases: &[ResolverCase]) {
    if let Some(mode) = env::var_os(CHILD_CASE) {
        let case = cases
            .iter()
            .copied()
            .find(|case| mode == case.name())
            .expect("unsupported fixture child scenario for this selector");
        case.assert_resolution();
        println!("resolver fixture completed {}", case.name());
        return;
    }

    let parent_environment = RESOLVER_ENV.iter().map(env::var_os).collect::<Vec<_>>();
    for &case in cases {
        run_resolver_child(selector, case);
    }
    assert!(
        RESOLVER_ENV.iter().map(env::var_os).eq(parent_environment),
        "resolver fixtures must leave the parent environment unchanged"
    );
}

fn run_resolver_child(selector: &str, case: ResolverCase) {
    let sandbox = ResolverSandbox::new();
    let install = sandbox.0.join("install");
    let app_data = sandbox.0.join("app_data");
    fs::create_dir(&install).unwrap();
    fs::create_dir(&app_data).unwrap();

    let log_path = sandbox.0.join("child.log");
    let log = File::create(&log_path).unwrap();
    let mut command = Command::new(env::current_exe().unwrap());
    command
        .args(["--exact", selector, "--nocapture"])
        .env_clear()
        .env(CHILD_CASE, case.name())
        .env("SKY_INSTALL_ROOT", &install)
        .env("SKY_APP_DATA_ROOT", &app_data)
        .env("LOCALAPPDATA", &app_data)
        .env("APPDATA", &app_data)
        .env("HOME", &app_data)
        .stdin(Stdio::null())
        .stdout(log.try_clone().unwrap())
        .stderr(log);
    // Keep the Windows loader's system directory without forwarding parent
    // resolver inputs, credentials or other application configuration.
    #[cfg(windows)]
    if let Some(system_root) = env::var_os("SystemRoot") {
        command.env("SystemRoot", system_root);
    }
    match case {
        ResolverCase::RelativeAppData => command.env("SKY_APP_DATA_ROOT", "."),
        ResolverCase::RelativeSongs => command.env("SKY_SONGS_DIR", "songs"),
        ResolverCase::NestedAppData => command.env("SKY_APP_DATA_ROOT", install.join("data")),
        ResolverCase::ExternalAppData => &mut command,
    };

    let mut child = command.spawn().expect("launch resolver fixture child");
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            result => {
                let killed = child.kill();
                let reaped = child.wait();
                break Err(format!(
                    "resolver child did not report exit within its watchdog: {result:?}; kill: {killed:?}; wait: {reaped:?}"
                ));
            }
        }
    };
    let output = fs::read_to_string(log_path).unwrap();
    let marker = format!("resolver fixture completed {}", case.name());
    assert!(
        status.as_ref().is_ok_and(|status| status.success())
            && output.lines().filter(|line| *line == marker).count() == 1,
        "resolver child {} ({selector}) did not complete: {status:?}\n{output}",
        case.name()
    );
}
