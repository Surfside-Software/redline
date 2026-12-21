//! The original download stays in place as the launcher and final fallback.
//! Only fully verified, atomically renamed version directories are launchable.
use aws_lc_rs::{digest, signature};
use semver::Version;
use serde::Deserialize;
use std::{
    env,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};
use zip::read::{ExtractOptions, SymlinkExtractAction, ZipArchive};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const RELEASES: &str = "https://github.com/Surfside-Software/redline/releases";
const PACKAGE: &str = if cfg!(windows) {
    "Redline-Windows-x64"
} else {
    "Redline-Linux-x64"
};
const APP: &str = if cfg!(windows) {
    "redline.exe"
} else {
    "redline"
};
const DAY: Duration = Duration::from_secs(86400);
const RETRY: Duration = Duration::from_secs(3600);

pub struct Updates {
    root: PathBuf,
    key: [u8; 32],
    current: Version,
}

#[derive(Deserialize)]
struct Release {
    package: String,
    version: Version,
    archive: String,
    app: String,
    encoder: Option<String>,
}

fn verify(path: &Path, expected: &str) -> Result<()> {
    let mut file = File::open(path)?;
    let mut hash = digest::Context::new(&digest::SHA256);
    let mut buf = [0; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    if hex::encode(hash.finish()) != expected {
        return Err("Update checksum mismatch".into());
    }
    Ok(())
}

impl Release {
    fn verify_files(&self, dir: &Path) -> Result<()> {
        verify(&dir.join(APP), &self.app)?;
        if cfg!(windows) {
            verify(
                &dir.join("ffmpeg.exe"),
                self.encoder.as_deref().ok_or("Missing encoder digest")?,
            )?;
        }
        Ok(())
    }
}

fn lock_file(path: PathBuf) -> io::Result<File> {
    File::options()
        .read(true)
        .append(true)
        .create(true)
        .open(path)
}

fn shared(dir: &Path) -> io::Result<File> {
    let file = lock_file(dir.with_added_extension("in-use"))?;
    file.try_lock_shared()?;
    Ok(file)
}

fn wait_for_start(mut child: Child, dir: &Path, lease: File, timeout: Duration) -> Result<()> {
    let ready = dir.join("ready");
    let start = Instant::now();
    while !ready.exists() {
        if let Some(status) = child.try_wait()? {
            // Never reopen a window after the user closed it normally.
            if status.success() || ready.exists() {
                return Ok(());
            }
            return Err("Update failed to start".into());
        }
        if start.elapsed() >= timeout {
            // A running review has its own shared lock, even without a marker.
            drop(lease);
            let guard = lock_file(dir.with_added_extension("in-use"))?;
            if guard.try_lock().is_err() || ready.exists() {
                return Ok(());
            }
            child.kill()?;
            child.wait()?;
            return Err("Update timed out before its first frame".into());
        }
        thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

impl Updates {
    pub fn new() -> Option<Self> {
        if !cfg!(all(
            target_arch = "x86_64",
            any(windows, target_os = "linux")
        )) {
            return None;
        }
        let (_, key) = option_env!("REDLINE_RELEASE")?.rsplit_once(':')?;
        Some(Self {
            key: hex::decode(key).ok()?.try_into().ok()?,
            root: dirs::data_local_dir()?.join("Redline/updates").join(key),
            current: Version::parse(env!("CARGO_PKG_VERSION")).ok()?,
        })
    }

    fn manifest(&self, data: &[u8]) -> Result<Release> {
        let (sig, json) = data
            .split_at_checked(64)
            .ok_or("Incomplete update manifest")?;
        signature::UnparsedPublicKey::new(&signature::ED25519, self.key)
            .verify(json, sig)
            .map_err(|_| "Invalid update signature")?;
        let release: Release = serde_json::from_slice(json)?;
        if release.package != PACKAGE
            || !release.version.pre.is_empty()
            || !release.version.build.is_empty()
        {
            return Err("Unexpected update target".into());
        }
        Ok(release)
    }

    fn versions(&self) -> Vec<Version> {
        let mut versions: Vec<_> = fs::read_dir(&self.root)
            .into_iter()
            .flatten()
            .filter_map(|e| Version::parse(e.ok()?.file_name().to_str()?).ok())
            .collect();
        versions.sort_unstable_by(|a, b| b.cmp(a));
        versions
    }

    pub fn forward(&self) -> bool {
        // A staged binary must never launch itself, even if a release was mislabeled.
        if let Ok(exe) = env::current_exe().and_then(fs::canonicalize)
            && let Ok(root) = self.root.canonicalize()
            && exe.parent().and_then(Path::parent) == Some(root.as_path())
        {
            return false;
        }
        for version in self.versions() {
            if version <= self.current {
                break;
            }
            let dir = self.root.join(version.to_string());
            if !dir.join("failed").exists()
                && let Ok(lease) = shared(&dir)
            {
                if self.launch(&dir, &version, lease).is_ok() {
                    return true;
                }
                let _ = fs::write(dir.join("failed"), []);
            }
        }
        false
    }

    fn launch(&self, dir: &Path, version: &Version, lease: File) -> Result<()> {
        let release = self.manifest(&fs::read(dir.join("manifest"))?)?;
        if release.version != *version {
            return Err("Wrong update version".into());
        }
        release.verify_files(dir)?;
        let child = Command::new(dir.join(APP))
            .args(env::args_os().skip(1))
            .spawn()?;
        wait_for_start(child, dir, lease, Duration::from_secs(90))
    }

    pub fn start(self) {
        // Hold the shared lock from the first frame through the entire session,
        // including if a full disk prevents writing the ready marker.
        let dir = self.root.join(self.current.to_string());
        let lease = if dir.is_dir() {
            let Ok(lease) = shared(&dir) else { return };
            let _ = fs::write(dir.join("ready"), []);
            Some(lease)
        } else {
            None
        };
        let _ = thread::Builder::new()
            .name("updates".into())
            .spawn(move || {
                let _lease = lease;
                loop {
                    let delay = self.check().unwrap_or(RETRY);
                    thread::sleep(delay);
                }
            });
    }

    // Keep two working releases. A long-running review may still need its encoder.
    fn prune(&self) {
        let mut working = 0;
        for version in self.versions() {
            let dir = self.root.join(version.to_string());
            if working < 2 {
                if dir.join("ready").exists() && !dir.join("failed").exists() {
                    working += 1;
                }
                continue;
            }
            if let Ok(file) = lock_file(dir.with_added_extension("in-use"))
                && file.try_lock().is_ok()
            {
                // The lock is outside the tree so Windows can remove the directory.
                if fs::remove_dir_all(&dir).is_ok() {
                    drop(file);
                    let _ = fs::remove_file(dir.with_added_extension("in-use"));
                }
            }
        }
    }

    fn check(&self) -> Result<Duration> {
        fs::create_dir_all(&self.root)?;
        let lock = lock_file(self.root.join("check.lock"))?;
        lock.try_lock()?;
        let checked = self.root.join("checked");
        if let Ok(time) = fs::metadata(&checked).and_then(|m| m.modified())
            && let Ok(age) = time.elapsed()
            && age < DAY
        {
            return Ok(DAY - age);
        }
        self.prune();
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                    .build(),
            )
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_per_read(Some(Duration::from_secs(60)))
            .timeout_global(Some(Duration::from_secs(60)))
            .build()
            .into();
        let data = agent
            .get(format!("{RELEASES}/latest/download/{PACKAGE}.update"))
            .call()?
            .body_mut()
            .with_config()
            .limit(4096)
            .read_to_vec()?;
        self.stage(&data, |url, file| {
            let mut response = agent
                .get(url)
                .config()
                .timeout_global(Some(Duration::from_secs(3600)))
                .build()
                .call()?;
            let mut body = response.body_mut().with_config().limit(128 << 20).reader();
            io::copy(&mut body, file)?;
            Ok(())
        })?;
        fs::write(checked, [])?;
        Ok(DAY)
    }

    fn stage(
        &self,
        data: &[u8],
        download: impl FnOnce(&str, &mut File) -> Result<()>,
    ) -> Result<()> {
        let release = self.manifest(data)?;
        let version = &release.version;
        let destination = self.root.join(version.to_string());
        if *version <= self.current || self.versions().first().is_some_and(|v| v > version) {
            return Ok(());
        }
        // Retry a damaged or failed version on the next check, without ever
        // accepting an older release or disturbing a session using its files.
        let repair = if destination.exists() {
            if !destination.join("failed").exists() {
                return Ok(());
            }
            let guard = lock_file(destination.with_added_extension("in-use"))?;
            guard.try_lock()?;
            Some(guard)
        } else {
            None
        };
        let url = format!("{RELEASES}/download/v{version}/{PACKAGE}.zip");
        // The process can exit mid-download. Only this worker holds check.lock.
        let staging = self.root.join("staging");
        if staging.exists() {
            fs::remove_dir_all(&staging)?;
        }
        fs::create_dir(&staging)?;
        let archive = staging.join("package.zip");
        download(&url, &mut File::create(&archive)?)?;
        verify(&archive, &release.archive)?;
        let dir = staging.join("app");
        let options = ExtractOptions::default()
            .with_size_limit(256 << 20)
            .symlink_action(SymlinkExtractAction::NoExtract);
        ZipArchive::new(File::open(&archive)?)?.extract_with_options(&dir, options)?;
        release.verify_files(&dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(dir.join(APP), fs::Permissions::from_mode(0o755))?;
        }
        fs::write(dir.join("manifest"), data)?;
        if repair.is_some() {
            fs::remove_dir_all(&destination)?;
        }
        // A Windows scanner can briefly hold the extracted executable open.
        for attempt in 0.. {
            match fs::rename(&dir, &destination) {
                Ok(()) => break,
                Err(e) if attempt < 5 && e.kind() == io::ErrorKind::PermissionDenied => {
                    thread::sleep(Duration::from_millis(300))
                }
                Err(e) => return Err(e.into()),
            }
        }
        let _ = fs::remove_dir_all(staging);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair};
    use std::io::{Cursor, Write};
    use zip::{ZipWriter, write::SimpleFileOptions};

    fn sha(bytes: &[u8]) -> String {
        hex::encode(digest::digest(&digest::SHA256, bytes))
    }

    fn fixture(root: &Path) -> (Updates, Ed25519KeyPair) {
        let pair = Ed25519KeyPair::generate().unwrap();
        let updates = Updates {
            root: root.into(),
            key: pair.public_key().as_ref().try_into().unwrap(),
            current: Version::new(1, 0, 0),
        };
        (updates, pair)
    }

    fn package(
        pair: &Ed25519KeyPair,
        version: &str,
        target: &str,
        app: &[u8],
    ) -> (Vec<u8>, Vec<u8>) {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(APP, SimpleFileOptions::default()).unwrap();
        zip.write_all(app).unwrap();
        if cfg!(windows) {
            zip.start_file("ffmpeg.exe", SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"encoder").unwrap();
        }
        let zip = zip.finish().unwrap().into_inner();
        let data = serde_json::to_vec(&serde_json::json!({
            "version": version, "package": target, "archive": sha(&zip),
            "app": sha(app), "encoder": sha(b"encoder")
        }))
        .unwrap();
        ([pair.sign(&data).as_ref(), &data].concat(), zip)
    }

    #[test]
    fn rejects_bad_signatures_wrong_targets_and_previews_before_downloading() {
        let tmp = tempfile::tempdir().unwrap();
        let (updates, pair) = fixture(tmp.path());
        let (mut bad, _) = package(&pair, "1.1.0", PACKAGE, b"app");
        bad[0] ^= 1;
        for data in [
            bad,
            vec![],
            package(&pair, "1.1.0", "other", b"app").0,
            package(&pair, "1.1.0-beta.1", PACKAGE, b"app").0,
        ] {
            assert!(updates.stage(&data, |_, _| panic!()).is_err());
        }
        for version in ["0.9.9", "1.0.0"] {
            let (data, _) = package(&pair, version, PACKAGE, b"app");
            updates.stage(&data, |_, _| panic!()).unwrap();
        }
        assert!(updates.versions().is_empty());
    }

    #[test]
    fn interrupted_download_retries_and_only_a_complete_verified_package_is_visible() {
        let tmp = tempfile::tempdir().unwrap();
        let (updates, pair) = fixture(tmp.path());
        let (data, zip) = package(&pair, "1.10.0", PACKAGE, b"app");
        assert!(
            updates
                .stage(&data, |_, f| Ok(f.write_all(&zip[..20])?))
                .is_err()
        );
        assert!(updates.versions().is_empty());
        updates
            .stage(&data, |url, f| {
                assert_eq!(url, format!("{RELEASES}/download/v1.10.0/{PACKAGE}.zip"));
                f.write_all(&zip)?;
                Ok(())
            })
            .unwrap();
        let dir = tmp.path().join("1.10.0");
        assert_eq!(fs::read(dir.join(APP)).unwrap(), b"app");
        assert!(!dir.join("ready").exists());
        let (older, _) = package(&pair, "1.9.0", PACKAGE, b"app");
        updates.stage(&older, |_, _| panic!()).unwrap();
        updates.stage(&data, |_, _| panic!()).unwrap();
        fs::write(
            dir.join(if cfg!(windows) { "ffmpeg.exe" } else { APP }),
            b"damaged",
        )
        .unwrap();
        assert!(!updates.forward());
        assert!(dir.join("failed").exists());
        let session = shared(&dir).unwrap();
        assert!(updates.stage(&data, |_, _| panic!()).is_err());
        drop(session);
        updates.stage(&data, |_, f| Ok(f.write_all(&zip)?)).unwrap();
        assert!(!dir.join("failed").exists());
        updates.manifest(&data).unwrap().verify_files(&dir).unwrap();
    }

    #[test]
    fn cleanup_retains_two_good_versions_and_live_sessions() {
        let tmp = tempfile::tempdir().unwrap();
        let (updates, _) = fixture(tmp.path());
        for version in ["1.0.0", "1.1.0", "1.2.0", "1.3.0"] {
            let dir = tmp.path().join(version);
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("ready"), []).unwrap();
        }
        fs::write(tmp.path().join("1.2.0/failed"), []).unwrap();
        let oldest = tmp.path().join("1.0.0");
        let session = shared(&oldest).unwrap();
        updates.prune();
        assert!(oldest.exists());
        drop(session);
        updates.prune();
        assert!(!oldest.exists());
        assert!(tmp.path().join("1.1.0").exists());
        fs::write(tmp.path().join("checked"), []).unwrap();
        assert!(updates.check().unwrap() > RETRY);
    }

    #[test]
    fn first_launch_handles_failure_timeout_and_success() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("1.1.0");
        fs::create_dir(&dir).unwrap();
        let run = |args: &[&str], timeout| {
            let child = Command::new(args[0])
                .args(&args[1..])
                .current_dir(&dir)
                .spawn()
                .unwrap();
            wait_for_start(child, &dir, shared(&dir).unwrap(), timeout)
        };
        #[cfg(windows)]
        let (fail, hang, start) = (
            &["cmd.exe", "/d", "/c", "exit", "1"][..],
            &["ping.exe", "-n", "10", "127.0.0.1"][..],
            &["cmd.exe", "/d", "/c", "mkdir", "ready"][..],
        );
        #[cfg(not(windows))]
        let (fail, hang, start) = (
            &["sh", "-c", "exit 1"][..],
            &["sleep", "10"][..],
            &["touch", "ready"][..],
        );
        assert!(run(fail, Duration::from_secs(10)).is_err());
        assert!(
            run(hang, Duration::ZERO)
                .unwrap_err()
                .to_string()
                .contains("timed out")
        );
        run(start, Duration::from_secs(10)).unwrap();
        assert!(dir.join("ready").exists());
    }

    #[cfg(unix)]
    #[test]
    fn early_exit_falls_back_to_previous_working_version() {
        let tmp = tempfile::tempdir().unwrap();
        let (updates, pair) = fixture(tmp.path());
        for (version, script) in [
            ("1.1.0", "#!/bin/sh\ntouch \"$(dirname \"$0\")/ready\"\n"),
            ("1.2.0", "#!/bin/sh\nexit 1\n"),
        ] {
            let (data, zip) = package(&pair, version, PACKAGE, script.as_bytes());
            updates.stage(&data, |_, f| Ok(f.write_all(&zip)?)).unwrap();
        }
        assert!(updates.forward());
        assert!(tmp.path().join("1.2.0/failed").exists());
        assert!(tmp.path().join("1.1.0/ready").exists());
    }
}
