//! Looking for a newer version on GitHub, and installing it.
//!
//! The latest release's description is a small JSON file; it gives the version, and each
//! file's address, size and SHA-256. The new version is only downloaded when the player
//! asks for it. On Windows, it takes the place of the .exe that's running, and the game
//! starts again. On Android, it's handed to Android's own installer.
//!
//! Files are fetched in the background: by curl on a computer (it comes with Windows 10
//! and 11, and with Mac) and by MainActivity on Android.

use crate::settings;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use tinyjson::JsonValue;

/// This version, from Cargo.toml.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const LATEST: &str = "https://api.github.com/repos/MoBeReal/mobe-solitaire/releases/latest";
const RELEASES: &str = "https://github.com/MoBeReal/mobe-solitaire/releases";

/// How the name of this system's file in a release ends (see .github/workflows/build.yml).
/// None where there's nothing to download: only the source.
const FILE_ENDING: Option<&str> = if cfg!(all(windows, target_arch = "x86_64")) {
    Some("-windows-x64.exe")
} else if cfg!(target_os = "android") {
    Some("-android.apk")
} else {
    None
};

/// Given to the new version when it's started in place of the old one.
const UPDATED: &str = "--updated";

/// Look again after this long, for a game that's never closed.
const CHECK_EVERY: f64 = 24.0 * 3600.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    /// The file for this system, if the release has one.
    pub file: Option<ReleaseFile>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReleaseFile {
    url: String,
    size: u64,
    sha256: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Haven't looked yet.
    Idle,
    Checking,
    UpToDate,
    /// There's a newer version.
    Found,
    Downloading,
    /// On Android: downloaded, and handed to the installer.
    Ready,
    /// In place, but the new version couldn't be started from here.
    Installed,
    Failed(&'static str),
}

pub struct Updates {
    pub state: State,
    /// The newer version, once one is found.
    pub newer: Option<Release>,
    /// When a check the player didn't ask for found it, to mention it for a while.
    pub noticed_at: Option<f64>,
    checked_at: Option<f64>,
    /// The check wasn't asked for, so nothing is said if it fails.
    quiet: bool,
    done: Option<Receiver<bool>>,
}

impl Updates {
    pub fn new() -> Updates {
        clean_up();
        Updates { state: State::Idle, newer: None, noticed_at: None, checked_at: None, quiet: true, done: None }
    }

    /// Look for a newer version, unless already busy.
    pub fn check(&mut self, now: f64, quiet: bool) {
        if self.done.is_some() {
            self.quiet &= quiet;
            return;
        }
        self.checked_at = Some(now);
        self.quiet = quiet;
        let Some(to) = settings::file(LATEST_FILE) else {
            self.fail(CANT_CHECK);
            return;
        };
        self.state = State::Checking;
        self.done = Some(fetch(LATEST, &to));
    }

    /// Get the newer version. It's installed when it arrives.
    pub fn download(&mut self) {
        if self.done.is_some() {
            return;
        }
        let Some(file) = self.newer.as_ref().and_then(|r| r.file.as_ref()) else { return };
        let Some(to) = download_path() else {
            self.fail(CANT_INSTALL);
            return;
        };
        self.quiet = false;
        self.state = State::Downloading;
        self.done = Some(fetch(&file.url, &to));
    }

    /// How much of the download is here, from 0 to 1.
    pub fn progress(&self) -> f32 {
        let size = self.newer.as_ref().and_then(|r| r.file.as_ref()).map_or(0, |f| f.size);
        let here = download_path().and_then(|p| std::fs::metadata(p).ok()).map_or(0, |m| m.len());
        (here as f32 / size.max(1) as f32).min(1.0)
    }

    /// Once per frame: start a check when one is due, and go on when a file has arrived.
    /// True when the new version is in place, and the game should start again.
    pub fn step(&mut self, now: f64, automatic: bool) -> bool {
        let settled = matches!(self.state, State::Idle | State::UpToDate);
        if automatic && settled && self.checked_at.is_none_or(|at| now - at > CHECK_EVERY) {
            self.check(now, true);
        }
        let Some(done) = &self.done else { return false };
        let arrived = match done.try_recv() {
            Ok(arrived) => arrived,
            Err(std::sync::mpsc::TryRecvError::Empty) => return false,
            Err(_) => false,
        };
        self.done = None;
        if self.state == State::Downloading {
            return self.downloaded(arrived);
        }
        let text = settings::file(LATEST_FILE).and_then(|p| {
            let text = std::fs::read_to_string(&p).ok();
            let _ = std::fs::remove_file(&p);
            text
        });
        match text.filter(|_| arrived).and_then(|t| read_release(&t, FILE_ENDING)) {
            Some(release) if is_newer(&release.version, VERSION) => {
                self.state = State::Found;
                self.newer = Some(release);
                self.noticed_at = self.quiet.then_some(now);
            }
            Some(_) => self.state = State::UpToDate,
            None => self.fail(CANT_CHECK),
        }
        false
    }

    fn downloaded(&mut self, arrived: bool) -> bool {
        let file = self.newer.as_ref().and_then(|r| r.file.as_ref());
        let (Some(file), Some(path)) = (file, download_path()) else { return false };
        if !arrived || !is_intact(&path, file) {
            let _ = std::fs::remove_file(&path);
            self.fail("The download didn't finish. Check the connection and try again.");
            return false;
        }
        self.install()
    }

    /// Install what has been downloaded. True if the game should now start again.
    pub fn install(&mut self) -> bool {
        #[cfg(target_os = "android")]
        {
            self.state = State::Ready;
            crate::phone::install_update();
            false
        }
        #[cfg(not(target_os = "android"))]
        {
            let replaced = this_program().is_some_and(|exe| replace(&exe).is_ok());
            if !replaced {
                self.fail(CANT_INSTALL);
            }
            replaced
        }
    }

    fn fail(&mut self, why: &'static str) {
        self.state = if self.quiet { State::Idle } else { State::Failed(why) };
    }
}

const LATEST_FILE: &str = "latest-release.json";
const CANT_CHECK: &str = "Couldn't reach GitHub. Check the connection and try again.";
const CANT_INSTALL: &str = "Couldn't replace the program in its folder. Get the new version from the release page instead.";

// ---------------------------------------------------------------------------
// Reading what GitHub says
// ---------------------------------------------------------------------------

/// The parts of a version such as "0.9.0" or "v0.9.0".
fn parts(version: &str) -> Option<[u32; 3]> {
    let mut numbers = version.strip_prefix('v').unwrap_or(version).split('.').map(|n| n.parse().ok());
    let parts = [numbers.next()??, numbers.next()??, numbers.next()??];
    numbers.next().is_none().then_some(parts)
}

fn is_newer(version: &str, than: &str) -> bool {
    matches!((parts(version), parts(than)), (Some(a), Some(b)) if a > b)
}

/// Read GitHub's description of a release, with the file whose name has this ending.
fn read_release(json: &str, ending: Option<&str>) -> Option<Release> {
    let json: JsonValue = json.parse().ok()?;
    let release: &std::collections::HashMap<String, JsonValue> = json.get()?;
    let tag: &String = release.get("tag_name")?.get()?;
    parts(tag)?;
    let files: Option<&Vec<JsonValue>> = release.get("assets").and_then(|a| a.get());
    let file = files.into_iter().flatten().find_map(|f| read_file(f, ending?));
    Some(Release { version: tag.trim_start_matches('v').to_string(), file })
}

fn read_file(json: &JsonValue, ending: &str) -> Option<ReleaseFile> {
    let file: &std::collections::HashMap<String, JsonValue> = json.get()?;
    let text = |key: &str| file.get(key).and_then(|v| v.get::<String>());
    let url = text("browser_download_url").filter(|u| u.starts_with(&format!("{}/download/", RELEASES)))?;
    let size: &f64 = file.get("size")?.get()?;
    let sha256 = text("digest")?.strip_prefix("sha256:")?;
    text("name")?.ends_with(ending).then(|| ReleaseFile { url: url.clone(), size: *size as u64, sha256: sha256.to_lowercase() })
}

/// Whether a download is exactly the file GitHub described.
fn is_intact(path: &Path, file: &ReleaseFile) -> bool {
    let Ok(bytes) = std::fs::read(path) else { return false };
    let sum: String = Sha256::digest(&bytes).iter().map(|b| format!("{:02x}", b)).collect();
    bytes.len() as u64 == file.size && sum == file.sha256
}

// ---------------------------------------------------------------------------
// Fetching and installing
// ---------------------------------------------------------------------------

/// Fetch a file in the background. Says whether it worked when it's done.
fn fetch(url: &str, to: &Path) -> Receiver<bool> {
    let (tx, rx) = channel();
    if let Some(folder) = to.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    start_fetch(url, to, tx);
    rx
}

#[cfg(target_os = "android")]
fn start_fetch(url: &str, to: &Path, done: Sender<bool>) {
    crate::phone::fetch(url, &to.to_string_lossy(), done);
}

#[cfg(not(target_os = "android"))]
fn start_fetch(url: &str, to: &Path, done: Sender<bool>) {
    let mut curl = std::process::Command::new(system_program("System32\\curl.exe", "curl"));
    // HTTPS only, also when GitHub passes the request on; give up if nothing comes.
    curl.args(["--fail", "--silent", "--location", "--proto", "=https", "--connect-timeout", "15", "--speed-limit", "1", "--speed-time", "30"]);
    curl.args(["--user-agent", "MoBeSolitaire", "--output"]).arg(to).arg(url);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        curl.creation_flags(CREATE_NO_WINDOW);
    }
    std::thread::spawn(move || {
        let _ = done.send(curl.status().is_ok_and(|s| s.success()));
    });
}

/// A program that comes with the system. On Windows, by its full path: a bare name could
/// find a stray program in the game's own folder, which is often Downloads.
#[cfg(not(target_os = "android"))]
fn system_program(windows: &str, elsewhere: &str) -> PathBuf {
    if cfg!(windows) {
        std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from).join(windows)
    } else {
        PathBuf::from(elsewhere)
    }
}

/// Where the new version is downloaded to. On a computer that's next to the program, so
/// that it only needs renaming, and a folder that can't be written to is noticed at once.
fn download_path() -> Option<PathBuf> {
    if cfg!(target_os = "android") {
        settings::file("update.apk") // MainActivity and UpdateFile know this name too
    } else {
        Some(beside(&this_program()?, ".new-version"))
    }
}

/// The running program's file. Found once: on some systems the answer changes when the
/// file is renamed.
fn this_program() -> Option<PathBuf> {
    static PROGRAM: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    PROGRAM.get_or_init(|| std::env::current_exe().ok()).clone()
}

/// The program's path with something added to its name.
fn beside(program: &Path, ending: &str) -> PathBuf {
    let mut name = program.as_os_str().to_owned();
    name.push(ending);
    PathBuf::from(name)
}

/// Put the downloaded version in the program's place, under the same name, so shortcuts
/// still work. Windows lets a running program be renamed, but not deleted: the new version
/// deletes it (see `clean_up`).
#[cfg_attr(target_os = "android", allow(dead_code))]
fn replace(program: &Path) -> std::io::Result<()> {
    let (new, old) = (beside(program, ".new-version"), beside(program, ".old-version"));
    let _ = std::fs::remove_file(&old);
    std::fs::rename(program, &old)?;
    std::fs::rename(&new, program).inspect_err(|_| {
        let _ = std::fs::rename(&old, program);
    })
}

/// Start the version that's now in this one's place.
pub fn start_new_version() -> bool {
    this_program().is_some_and(|exe| std::process::Command::new(exe).arg(UPDATED).spawn().is_ok())
}

/// Whether this is the first start after an update.
pub fn just_updated() -> bool {
    std::env::args().any(|a| a == UPDATED)
}

/// Remove what an update left behind.
fn clean_up() {
    let _ = download_path().map(std::fs::remove_file);
    if cfg!(target_os = "android") {
        return;
    }
    let Some(old) = this_program().map(|p| beside(&p, ".old-version")).filter(|p| p.exists()) else { return };
    std::thread::spawn(move || {
        // The old version may still be closing.
        for _ in 0..20 {
            if std::fs::remove_file(&old).is_ok() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    });
}

/// Open the latest release's page in the browser.
pub fn open_release_page() -> bool {
    let page = format!("{}/latest", RELEASES);
    #[cfg(target_os = "android")]
    {
        crate::phone::open_page(&page);
        true
    }
    #[cfg(not(target_os = "android"))]
    {
        let opener = system_program("explorer.exe", if cfg!(target_os = "macos") { "open" } else { "xdg-open" });
        std::process::Command::new(opener).arg(page).spawn().is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASE: &str = r#"{
        "tag_name": "v0.10.0",
        "body": "Says \"tag_name\": \"v9.9.9\" in its notes",
        "assets": [
            {"name": "MoBeSolitaire-v0.10.0-android.apk", "size": 11, "digest": "sha256:AB12",
             "browser_download_url": "https://github.com/MoBeReal/mobe-solitaire/releases/download/v0.10.0/MoBeSolitaire-v0.10.0-android.apk"},
            {"name": "MoBeSolitaire-v0.10.0-windows-x64.exe", "size": 22, "digest": "sha256:cd34",
             "browser_download_url": "https://example.com/MoBeSolitaire-v0.10.0-windows-x64.exe"}
        ]
    }"#;

    #[test]
    fn versions_compare_by_number() {
        assert!(is_newer("v0.10.0", "0.9.0"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(!is_newer("0.9.0", "0.9.0"));
        assert!(!is_newer("0.8.9", "0.9.0"));
        assert!(!is_newer("v1.0.0-beta", "0.9.0"), "not a version we make");
        assert!(parts(VERSION).is_some());
    }

    #[test]
    fn reads_a_release() {
        let r = read_release(RELEASE, Some("-android.apk")).unwrap();
        assert_eq!(r.version, "0.10.0");
        let file = r.file.unwrap();
        assert_eq!((file.size, file.sha256.as_str()), (11, "ab12"));
        assert!(file.url.ends_with("/v0.10.0/MoBeSolitaire-v0.10.0-android.apk"));
        // Only files from this project's own releases count.
        assert_eq!(read_release(RELEASE, Some("-windows-x64.exe")).unwrap().file, None);
        assert_eq!(read_release(RELEASE, None).unwrap().file, None);
        assert_eq!(read_release("{\"message\": \"Not Found\"}", None), None);
        assert_eq!(read_release("<html>", None), None);
    }

    #[test]
    fn a_damaged_download_is_refused() {
        let path = std::env::temp_dir().join(format!("solitaire-intact-{}", std::process::id()));
        std::fs::write(&path, "abc").unwrap();
        let sha256 = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".to_string();
        let file = ReleaseFile { url: String::new(), size: 3, sha256 };
        assert!(is_intact(&path, &file));
        std::fs::write(&path, "abd").unwrap();
        assert!(!is_intact(&path, &file));
        std::fs::remove_file(&path).unwrap();
        assert!(!is_intact(&path, &file));
    }

    #[test]
    fn the_new_version_takes_the_old_ones_place() {
        let folder = std::env::temp_dir().join(format!("solitaire-replace-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let program = folder.join("game-v1.0.0.exe");
        std::fs::write(&program, "old").unwrap();
        // Nothing downloaded: the program stays.
        assert!(replace(&program).is_err());
        assert_eq!(std::fs::read_to_string(&program).unwrap(), "old");
        std::fs::write(beside(&program, ".new-version"), "new").unwrap();
        replace(&program).unwrap();
        assert_eq!(std::fs::read_to_string(&program).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(beside(&program, ".old-version")).unwrap(), "old");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_running_program_can_be_replaced() {
        let folder = std::env::temp_dir().join(format!("solitaire-running-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let program = folder.join("game.exe");
        std::fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
        let mut running = std::process::Command::new(&program).args(["--ignored", "--exact", "update::tests::stays_open"]).spawn().unwrap();
        std::fs::write(beside(&program, ".new-version"), "new").unwrap();
        // Windows can keep the file to itself for a moment while the program starts (error 32).
        let started = std::time::Instant::now();
        let mut replaced = replace(&program);
        while replaced.as_ref().is_err_and(|e| e.raw_os_error() == Some(32)) && started.elapsed().as_secs() < 5 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            replaced = replace(&program);
        }
        let still_open = running.try_wait().unwrap().is_none();
        running.kill().unwrap();
        running.wait().unwrap();
        replaced.unwrap();
        assert!(still_open);
        assert_eq!(std::fs::read_to_string(&program).unwrap(), "new");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Not a test: the running program for the one above.
    #[test]
    #[ignore]
    fn stays_open() {
        std::thread::sleep(std::time::Duration::from_secs(20));
    }

    /// Uses the internet, so only when asked: `cargo test fetches_the_latest -- --ignored`.
    #[test]
    #[ignore]
    fn fetches_the_latest_release() {
        let folder = std::env::temp_dir().join(format!("solitaire-fetch-{}", std::process::id()));
        let path = folder.join("fetched");
        assert!(fetch(LATEST, &path).recv().unwrap());
        for ending in ["-windows-x64.exe", "-android.apk"] {
            let release = read_release(&std::fs::read_to_string(&path).unwrap(), Some(ending)).unwrap();
            let file = release.file.unwrap();
            let download = folder.join("download");
            assert!(fetch(&file.url, &download).recv().unwrap());
            assert!(is_intact(&download, &file));
        }
        assert!(!fetch(&format!("{}/download/none", RELEASES), &path).recv().unwrap());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
