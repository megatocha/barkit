//! Updates from GitHub Releases. A thread asks for the latest release a few times a day, checks the
//! download and puts it in place of the exe. The window then restarts the program at a quiet moment.
//!
//! With updates turned off it makes no requests by itself, only when somebody asks to look.

use crate::startup;
use std::io::{Error, Result, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;
use windows::Data::Json::JsonObject;
use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows::Win32::System::Threading::*;
use windows::core::{HSTRING, PWSTR, h, w};

/// After a start Windows has enough to do, and the network may not be there yet.
const FIRST: Duration = Duration::from_secs(15);
const NEXT: Duration = Duration::from_secs(4 * 3600);
const AFTER_FAILURE: Duration = Duration::from_secs(20 * 60);
/// The exe is under one megabyte. Something this large is not it.
const LIMIT: usize = 32 << 20;
const PROBE: Duration = Duration::from_secs(20);
const GLANCE: Duration = Duration::from_secs(120);

/// With this argument a program only answers with its exit code whether there is a newer release.
const CHECK: &str = "--check";
/// With this one it only tells its version.
const VERSION: &str = "--version";
const LATEST_ALREADY: i32 = 10;
const NEWER: i32 = 11;
const UNKNOWN: i32 = 12;

/// A program that is released on GitHub and updates itself from there.
#[derive(Clone, Copy, Debug)]
pub struct Program {
    /// The owner and the name, such as `megatocha/BudsBar`.
    pub repository: &'static str,
    /// The exe in the release. The tag of the release is the version with a `v` before it.
    pub file: &'static str,
    pub version: &'static str,
    /// Only official builds replace themselves: a build of your own must not turn into somebody else's.
    pub official: bool,
}

/// Downloads a file. Tests and demos bring their own.
pub type Fetch = Box<dyn Fn(&str) -> Result<Vec<u8>> + Send>;

#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// The new exe is in place, a restart is all that is left.
    Installed,
    /// There is a newer version, but the exe can't be replaced here.
    Available(String),
    /// Somebody has asked, and there is no answer yet.
    Looking,
    /// Two answers for somebody who has asked: nothing newer, and no way to learn it. A check that nobody has asked
    /// for doesn't tell them.
    Latest,
    Failed,
}

/// What the thread is told.
enum Ask {
    Turn(bool),
    Look,
}

pub struct Updater {
    ask: Sender<Ask>,
    news: Receiver<News>,
}

impl Updater {
    /// `notify` is called from the thread when there is news.
    pub fn start(program: Program, fetch: Fetch, on: bool, notify: impl Fn() + Send + 'static) -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        let (ask, asked) = channel();
        let (tell, news) = channel();
        let work = move || {
            clean(&exe);
            let (mut on, mut pause) = (on, FIRST);
            loop {
                let heard = if on { asked.recv_timeout(pause) } else { asked.recv().map_err(Into::into) };
                let by_hand = match heard {
                    // Just turned on: look at once.
                    Ok(Ask::Turn(now)) => {
                        (on, pause) = (now, Duration::from_secs(1));
                        continue;
                    }
                    Ok(Ask::Look) => true,
                    Err(RecvTimeoutError::Timeout) => false,
                    Err(RecvTimeoutError::Disconnected) => return,
                };
                let found =
                    if program.possible() { program.check_apart(&fetch, &exe) } else { program.check(&fetch, &exe) };
                pause = if found.is_ok() { NEXT } else { AFTER_FAILURE };
                let found = match found {
                    Ok(Some(found)) => found,
                    Ok(None) if by_hand => News::Latest,
                    Err(_) if by_hand => News::Failed,
                    _ => continue,
                };
                let installed = found == News::Installed;
                let _ = tell.send(found);
                notify();
                if installed {
                    return;
                }
            }
        };
        std::thread::Builder::new().name("update".into()).stack_size(256 * 1024).spawn(work).ok()?;
        Some(Self { ask, news })
    }

    pub fn turn(&self, on: bool) {
        let _ = self.ask.send(Ask::Turn(on));
    }

    /// Looks for a new version now, even with updates turned off, and always answers. Returns what to tell meanwhile.
    pub fn look(&self) -> News {
        if self.ask.send(Ask::Look).is_ok() { News::Looking } else { News::Failed }
    }

    pub fn news(&self) -> Option<News> {
        self.news.try_iter().last()
    }
}

impl Program {
    /// The new exe is started with an argument to learn whether it works here, and the old one to look for a release.
    /// Then this is the code to exit with, and nothing else has to be done.
    pub fn asked(&self) -> Option<i32> {
        let asked = |what: &str| std::env::args().any(|a| a == what);
        if asked(VERSION) {
            let _ = writeln!(std::io::stdout(), "{}", self.version);
            return Some(0);
        }
        asked(CHECK).then(|| self.glance(&self.download()))
    }

    /// The Microsoft Store, winget and Scoop bring updates themselves and expect the exe to stay the way they put it.
    pub fn possible(&self) -> bool {
        let exe = std::env::current_exe().unwrap_or_default().to_string_lossy().to_lowercase();
        let managed = [r"\winget\packages\", r"\scoop\apps\"].iter().any(|folder| exe.contains(folder));
        self.official && !managed && !startup::packaged()
    }

    /// The page with all releases.
    pub fn releases(&self) -> HSTRING {
        HSTRING::from(format!("https://github.com/{}/releases", self.repository))
    }

    fn latest(&self) -> String {
        format!("https://api.github.com/repos/{}/releases/latest", self.repository)
    }

    fn downloads(&self) -> String {
        format!("https://github.com/{}/releases/download/", self.repository)
    }

    /// The real GitHub.
    pub fn download(&self) -> Fetch {
        let name = self.repository.rsplit('/').next().unwrap_or_default();
        let agent = format!("{name}/{}", self.version);
        Box::new(move |url| download(&agent, url))
    }

    /// A server with a single release, for demos and tests.
    pub fn pretend(&self, version: &str, exe: PathBuf) -> Fetch {
        let (file, url) = (self.file, format!("{}v{version}/{}", self.downloads(), self.file));
        let tag = format!("v{version}");
        Box::new(move |asked| {
            let bytes = std::fs::read(&exe)?;
            if asked == url {
                return Ok(bytes);
            }
            let digest = sha256(&bytes);
            let asset = format!(r#"{{"name":"{file}","browser_download_url":"{url}","digest":"sha256:{digest}"}}"#);
            Ok(format!(r#"{{"tag_name":"{tag}","assets":[{asset}]}}"#).into_bytes())
        })
    }

    /// What the process started with `CHECK` does.
    fn glance(&self, fetch: &Fetch) -> i32 {
        match self.newer(fetch) {
            Ok(None) => LATEST_ALREADY,
            Ok(Some(_)) => NEWER,
            Err(_) => UNKNOWN,
        }
    }

    /// The network libraries of Windows keep more than a megabyte after the first request and never give it back.
    /// So a process of its own looks for a new release, and this one goes to the network only when there is something
    /// to download, or when that process doesn't work here.
    fn check_apart(&self, fetch: &Fetch, exe: &Path) -> Result<Option<News>> {
        match run(exe, CHECK, GLANCE).map(|code| code as i32) {
            Ok(LATEST_ALREADY) => Ok(None),
            Ok(UNKNOWN) => Err(Error::other("no answer from GitHub")),
            _ => self.check(fetch, exe),
        }
    }

    /// The latest release, if it is newer than this program.
    fn newer(&self, fetch: &Fetch) -> Result<Option<Release>> {
        let answer = String::from_utf8(fetch(&self.latest())?).map_err(Error::other)?;
        let release = self.parse(&answer).ok_or_else(|| Error::other("not a release of this program"))?;
        Ok((release.version > version(self.version).unwrap_or_default()).then_some(release))
    }

    fn check(&self, fetch: &Fetch, exe: &Path) -> Result<Option<News>> {
        let Some(release) = self.newer(fetch)? else { return Ok(None) };
        let bytes = fetch(&release.url)?;
        if sha256(&bytes) != release.sha256 {
            return Err(Error::other("the download is damaged"));
        }
        match replace(exe, &bytes) {
            Ok(()) => Ok(Some(News::Installed)),
            Err(_) => {
                let _ = std::fs::remove_file(fresh(exe));
                let (major, minor, patch) = release.version;
                Ok(Some(News::Available(format!("{major}.{minor}.{patch}"))))
            }
        }
    }

    fn parse(&self, json: &str) -> Option<Release> {
        let release = JsonObject::Parse(&HSTRING::from(json)).ok()?;
        let text = |object: &JsonObject, key| Some(object.GetNamedString(key).ok()?.to_string_lossy());
        let assets = release.GetNamedArray(h!("assets")).ok()?;
        let asset = (0..assets.Size().ok()?)
            .filter_map(|i| assets.GetObjectAt(i).ok())
            .find(|asset| text(asset, h!("name")).is_some_and(|name| name == self.file))?;
        let url = text(&asset, h!("browser_download_url")).filter(|url| url.starts_with(&self.downloads()))?;
        let sha256 = text(&asset, h!("digest"))?.strip_prefix("sha256:")?.to_lowercase();
        Some(Release { version: version(&text(&release, h!("tag_name"))?)?, url, sha256 })
    }
}

/// Starts the program that is now in place of this one.
pub fn restart() {
    let Ok(exe) = std::env::current_exe() else { return };
    let start = || launch(&exe, "", PROCESS_CREATION_FLAGS(0));
    if start().is_err() && std::fs::rename(exe.with_extension("old"), &exe).is_ok() {
        let _ = start();
    }
}

type Version = (u32, u32, u32);

fn version(text: &str) -> Option<Version> {
    let mut numbers = text.trim_start_matches('v').split('.').map(|n| n.parse().ok());
    let version = (numbers.next()??, numbers.next()??, numbers.next()??);
    numbers.next().is_none().then_some(version)
}

#[derive(Debug, PartialEq)]
struct Release {
    version: Version,
    url: String,
    /// In hex, computed by GitHub when the file was uploaded.
    sha256: String,
}

fn sha256(bytes: &[u8]) -> String {
    let mut hash = [0u8; 32];
    let status = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut hash) };
    if status.is_ok() { hash.iter().map(|b| format!("{b:02x}")).collect() } else { String::new() }
}

fn fresh(exe: &Path) -> PathBuf {
    exe.with_extension("new")
}

/// A running exe can't be overwritten, but it can be renamed.
fn replace(exe: &Path, bytes: &[u8]) -> Result<()> {
    let (fresh, old) = (fresh(exe), exe.with_extension("old"));
    std::fs::write(&fresh, bytes)?;
    probe(&fresh)?;
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old)?;
    std::fs::rename(&fresh, exe).inspect_err(|_| drop(std::fs::rename(&old, exe)))
}

/// An antivirus or Smart App Control may refuse the new exe. Better to learn it while the old one is still running.
fn probe(exe: &Path) -> Result<()> {
    let code = run(exe, VERSION, PROBE)?;
    if code == 0 { Ok(()) } else { Err(Error::other(format!("the new version fails with {code:#x}"))) }
}

/// Waits for the process to finish and returns its exit code.
fn run(exe: &Path, arguments: &str, limit: Duration) -> Result<u32> {
    let child = launch(exe, arguments, CREATE_NO_WINDOW)?;
    let handle = HANDLE(child.as_raw_handle());
    if unsafe { WaitForSingleObject(handle, limit.as_millis() as u32) } != WAIT_OBJECT_0 {
        let _ = unsafe { TerminateProcess(handle, 1) };
        return Err(Error::other("the process hangs"));
    }
    let mut code = 0;
    unsafe { GetExitCodeProcess(handle, &mut code)? };
    Ok(code)
}

/// `std::process::Command` can do it too, but it makes the exe 48 KB larger. Part of that is how to run
/// batch files through `cmd.exe`, and we never do it.
fn launch(exe: &Path, arguments: &str, flags: PROCESS_CREATION_FLAGS) -> Result<OwnedHandle> {
    let mut line: Vec<u16> = format!("\"{}\" {arguments}\0", exe.display()).encode_utf16().collect();
    let startup = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut started = PROCESS_INFORMATION::default();
    let (name, line) = (HSTRING::from(exe), Some(PWSTR(line.as_mut_ptr())));
    unsafe {
        CreateProcessW(&name, line, None, None, false, flags, None, None, &startup, &mut started)?;
        drop(OwnedHandle::from_raw_handle(started.hThread.0));
        Ok(OwnedHandle::from_raw_handle(started.hProcess.0))
    }
}

/// Removes what the last update left. The old program may still be closing, so it takes a few attempts.
fn clean(exe: &Path) {
    for file in [fresh(exe), exe.with_extension("old")] {
        for _ in 0..10 {
            if !file.exists() || std::fs::remove_file(&file).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
}

/// Downloads over HTTPS with the proxy and the certificates of Windows.
fn download(agent: &str, url: &str) -> Result<Vec<u8>> {
    struct Handle(*mut std::ffi::c_void);

    impl Handle {
        fn new(raw: *mut std::ffi::c_void) -> Result<Self> {
            if raw.is_null() { Err(Error::last_os_error()) } else { Ok(Self(raw)) }
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            let _ = unsafe { WinHttpCloseHandle(self.0) };
        }
    }

    let address = url.strip_prefix("https://").and_then(|rest| rest.split_once('/'));
    let (host, path) = address.ok_or_else(|| Error::other("not an https address"))?;
    unsafe {
        let session =
            Handle::new(WinHttpOpen(&HSTRING::from(agent), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        let connection = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), 443, 0))?;
        let path = HSTRING::from(format!("/{path}"));
        let request =
            WinHttpOpenRequest(connection.0, w!("GET"), &path, None, None, std::ptr::null(), WINHTTP_FLAG_SECURE);
        let request = Handle::new(request)?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
        let (mut status, mut size) = (0u32, 4u32);
        let query = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
        WinHttpQueryHeaders(request.0, query, None, Some(&raw mut status as _), &mut size, std::ptr::null_mut())?;
        if status != 200 {
            return Err(Error::other(format!("the server answered {status}")));
        }
        let mut bytes = Vec::new();
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            let mut read = 0;
            WinHttpReadData(request.0, chunk.as_mut_ptr() as _, chunk.len() as u32, &mut read)?;
            if read == 0 {
                return Ok(bytes);
            }
            bytes.extend(&chunk[..read as usize]);
            if bytes.len() > LIMIT {
                return Err(Error::other("the file is too large"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROGRAM: Program =
        Program { repository: "megatocha/Program", file: "Program.exe", version: "1.2.3", official: false };
    const HASH: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn answer(tag: &str, url: &str) -> String {
        let (file, downloads) = (PROGRAM.file, PROGRAM.downloads());
        format!(
            r#"{{"tag_name":"{tag}","body":"\"assets\"","assets":[
                {{"name":"Program.msix","browser_download_url":"{downloads}x","digest":null}},
                {{"name":"{file}","browser_download_url":"{url}","digest":"sha256:{HASH}"}}]}}"#
        )
    }

    #[test]
    fn reads_the_release() {
        assert_eq!(sha256(b"abc"), HASH);
        let url = format!("{}v1.20.3/{}", PROGRAM.downloads(), PROGRAM.file);
        let release = PROGRAM.parse(&answer("v1.20.3", &url)).unwrap();
        assert_eq!(release, Release { version: (1, 20, 3), url, sha256: HASH.into() });
        assert_eq!(PROGRAM.parse(&answer("v1.20.3", "https://example.com/Program.exe")), None, "only our releases");
        assert_eq!(PROGRAM.parse(r#"{"message":"Not Found"}"#), None);
        assert_eq!(["1.2", "v1.2.3-beta", "", "1.2.3.4"].map(version), [None; 4]);
        assert!(version("v0.10.0") > version("0.9.9"));
    }

    #[test]
    fn replaces_the_exe_and_never_loses_it() {
        let folder = std::env::temp_dir().join(format!("barkit-{}-update", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let exe = folder.join(PROGRAM.file);
        std::fs::write(&exe, "old").unwrap();
        let now = || std::fs::read(&exe).unwrap();
        // Cargo takes `--version` and exits well, that is all the update asks from a new exe.
        let good = std::fs::read(std::env::var_os("CARGO").expect("tests run under cargo")).unwrap();

        let (cargo, junk) = (std::env::var_os("CARGO").unwrap(), folder.join("junk"));
        std::fs::write(&junk, "not an exe").unwrap();
        assert_eq!(PROGRAM.check(&PROGRAM.pretend(PROGRAM.version, cargo.clone().into()), &exe).unwrap(), None);
        assert_eq!(PROGRAM.glance(&PROGRAM.pretend(PROGRAM.version, cargo.clone().into())), LATEST_ALREADY);
        assert_eq!(PROGRAM.glance(&PROGRAM.pretend("99.0.0", cargo.clone().into())), NEWER);
        assert_eq!(PROGRAM.glance(&PROGRAM.pretend("99.0.0", folder.join("nothing"))), UNKNOWN);
        // A process that can't start or answers something else must not leave the program without updates.
        for exe in [&junk, &PathBuf::from(&cargo)] {
            assert_eq!(
                PROGRAM.check_apart(&PROGRAM.pretend(PROGRAM.version, cargo.clone().into()), exe).unwrap(),
                None
            );
            assert!(
                PROGRAM.check_apart(&PROGRAM.pretend("99.0.0", folder.join("nothing")), exe).is_err(),
                "it has looked itself"
            );
        }
        let broken = PROGRAM.check(&PROGRAM.pretend("99.0.0", junk.clone()), &exe).unwrap();
        assert_eq!(broken, Some(News::Available("99.0.0".into())));
        let honest = PROGRAM.pretend("99.0.0", junk.clone());
        let damaged: Fetch =
            Box::new(move |url| honest(url).map(|b| if url == PROGRAM.latest() { b } else { b"cut".to_vec() }));
        assert!(PROGRAM.check(&damaged, &exe).is_err(), "a wrong hash");
        assert_eq!(now(), b"old");
        std::fs::remove_file(junk).unwrap();

        assert_eq!(PROGRAM.check(&PROGRAM.pretend("99.0.0", cargo.into()), &exe).unwrap(), Some(News::Installed));
        assert!(now() == good && exe.with_extension("old").exists());
        clean(&exe);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1, "nothing but the exe is left");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn answers_when_asked() {
        let exe = PathBuf::from(std::env::var_os("CARGO").unwrap());
        // Updates are turned off, and it looks all the same.
        for (exe, answer) in [(exe, News::Latest), (PathBuf::from("nothing"), News::Failed)] {
            let (tell, told) = channel();
            let fetch = PROGRAM.pretend(PROGRAM.version, exe);
            let updater = Updater::start(PROGRAM, fetch, false, move || _ = tell.send(())).unwrap();
            for _ in 0..2 {
                assert_eq!(updater.look(), News::Looking);
                told.recv_timeout(Duration::from_secs(20)).unwrap();
                assert_eq!(updater.news(), Some(answer.clone()));
            }
        }
    }

    #[test]
    #[ignore = "needs the internet"]
    fn live() {
        let answer =
            download("barkit", "https://api.github.com/repos/xanderfrangos/twinkle-tray/releases/latest").unwrap();
        assert!(String::from_utf8(answer).unwrap().contains("\"tag_name\""));
        let error = download("barkit", "https://api.github.com/repos/megatocha/no-such-repository/releases/latest")
            .unwrap_err();
        assert_eq!(error.to_string(), "the server answered 404");
        // Downloads come from another host, so redirects have to work.
        download("barkit", "https://github.com/xanderfrangos/twinkle-tray/releases/latest").unwrap();
    }
}
