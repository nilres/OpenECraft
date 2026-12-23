//! Updates of the installed editor from the releases on GitHub
//! ([`openecraft_client::update`]). [`Updater::start`] looks for a newer release on a
//! thread of its own, downloads the file of the installation, checks it against the
//! `SHA256SUMS` of the release and installs it: an AppImage and the macOS app bundles
//! are replaced at once (the running program keeps its files), the Windows setup runs
//! silently when the editor ends ([`Updater::finish`]). A disk image macOS does not let
//! replace the bundles is kept for the user to install by hand ([`State::Downloaded`]).
//! Other installations (packages of a distribution, the Linux archive, a build of the
//! sources, an app bundle the user cannot write) are only told of the new version.
//! Nothing waits for the network: without a connection the check ends quietly. The
//! [`Policy`] of the user decides whether a check at start installs, only offers or does
//! not happen; a release can be skipped ([`Wish::skip`]) and a ready Windows setup held
//! back for one session ([`Updater::hold`]). No UI code; `App` shows the [`State`].

use openecraft_client::ehttp;
use openecraft_client::update::{self, Package, Version};
use openecraft_i18n::{tr, tr_fmt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

/// Set (to anything) it keeps the editor from looking for updates when it starts.
pub const DISABLE_VAR: &str = "OPENECRAFT_NO_UPDATE_CHECK";

/// The setup runs without questions but with its progress; Inno Setup closes what still
/// uses the files and keeps the folder, components and tasks of the installation
/// (programs that do not close are moved aside: `installer/windows/openecraft.iss`).
const SETUP_ARGS: [&str; 5] = ["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-", "/CLOSEAPPLICATIONS"];

/// What the editor does about new releases (Settings › Updates).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Policy {
    /// Looks when it starts, downloads a new release and installs it.
    #[default]
    Automatic,
    /// Looks when it starts and offers a new release; installs it when the user says so.
    Ask,
    /// Never looks on its own: only File › Help › Check for updates does.
    Off,
}

impl Policy {
    pub const ALL: [Policy; 3] = [Policy::Automatic, Policy::Ask, Policy::Off];

    pub fn title(self) -> &'static str {
        match self {
            Policy::Automatic => tr("Install updates automatically"),
            Policy::Ask => tr("Tell me of new releases, install them when I say so"),
            Policy::Off => tr("Do not look for updates"),
        }
    }

    /// The editor looks for a new release when it starts.
    pub fn looks_at_start(self) -> bool {
        self != Policy::Off
    }

    /// What a check (at start or asked for) may do: install only with automatic
    /// updates; a skipped version is passed over only at start.
    pub fn wish(self, manual: bool, skipped: &str) -> Wish {
        Wish { offer_only: self != Policy::Automatic, skip: if manual { String::new() } else { skipped.to_string() } }
    }
}

/// What a check may do with a new release.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wish {
    /// Only offer it ([`State::Offered`]), do not download it.
    pub offer_only: bool,
    /// A version the user skipped: found, it is passed over ([`State::Skipped`]).
    pub skip: String,
}

/// How the running editor was installed.
#[derive(Clone, Debug, PartialEq)]
pub enum Install {
    /// By the Windows setup: the folder of the program.
    WindowsSetup(PathBuf),
    /// The AppImage file (`$APPIMAGE`).
    AppImage(PathBuf),
    /// The app bundle (`…/OpenECraft.app`) in a folder the editor can write.
    MacBundle(PathBuf),
    /// Packages of a distribution, the archives, a build of the sources.
    Other,
}

impl Install {
    pub fn detect() -> Install {
        match std::env::current_exe() {
            Ok(exe) => Install::of(std::env::consts::OS, &exe, std::env::var_os("APPIMAGE").map(PathBuf::from)),
            Err(_) => Install::Other,
        }
    }

    /// The installation of the program `exe` on `os` (`$APPIMAGE` on Linux).
    fn of(os: &str, exe: &Path, appimage: Option<PathBuf>) -> Install {
        match os {
            "windows" => setup_dir(exe).map_or(Install::Other, Install::WindowsSetup),
            "linux" => appimage.filter(|p| p.is_file()).map_or(Install::Other, Install::AppImage),
            "macos" => bundle_of(exe).filter(|b| replaceable(b)).map_or(Install::Other, Install::MacBundle),
            _ => Install::Other,
        }
    }

    /// The file of a release that updates this installation; None for one that is
    /// updated otherwise (package manager, by hand).
    pub fn package(&self) -> Option<Package> {
        match self {
            Install::WindowsSetup(_) => Some(Package::WindowsSetup),
            Install::AppImage(_) => Some(Package::AppImage),
            Install::MacBundle(_) => Some(Package::MacDiskImage),
            Install::Other => None,
        }
    }

    /// Installs the checked download `bytes` (named `file`); the Windows setup is only
    /// saved in `staging` and its path returned, it runs when the editor ends.
    fn apply(&self, bytes: &[u8], file: &str, staging: &Path) -> Result<Option<PathBuf>, String> {
        match self {
            Install::WindowsSetup(_) => save(staging, file, bytes).map(Some),
            Install::AppImage(path) => replace_file(path, bytes).map(|()| None),
            Install::MacBundle(bundle) => {
                let dmg = save(staging, file, bytes)?;
                // Kept when it fails: the user installs it by hand.
                install_disk_image(&dmg, bundle, staging)?;
                let _ = std::fs::remove_file(&dmg);
                Ok(None)
            }
            Install::Other => Ok(None),
        }
    }
}

/// The folder of a program installed by the setup: its uninstaller is next to it.
fn setup_dir(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    let uninstaller = std::fs::read_dir(dir).ok()?.flatten().any(|e| {
        let name = e.file_name().to_string_lossy().to_lowercase();
        name.starts_with("unins") && name.ends_with(".exe")
    });
    uninstaller.then(|| dir.to_path_buf())
}

/// The app bundle of a program in `….app/Contents/MacOS/`.
fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let bundle = contents.parent()?;
    (macos.file_name()? == "MacOS" && contents.file_name()? == "Contents" && bundle.extension()? == "app").then(|| bundle.to_path_buf())
}

/// A bundle the editor can replace: not the read-only copy Gatekeeper starts of an app
/// that was not moved out of its download (App Translocation), nor one on the disk
/// image or in a folder the user cannot write (`/Applications` of a standard user).
fn replaceable(bundle: &Path) -> bool {
    !translocated(bundle) && bundle.parent().is_some_and(writable)
}

fn translocated(bundle: &Path) -> bool {
    bundle.components().any(|c| c.as_os_str() == "AppTranslocation")
}

/// A file can be made in `dir` (the permissions do not tell of read-only volumes).
fn writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".openecraft-update-{}", std::process::id()));
    let made = std::fs::OpenOptions::new().write(true).create_new(true).open(&probe).is_ok();
    if made {
        let _ = std::fs::remove_file(&probe);
    }
    made
}

/// Where the update of an installation is shown in the editor.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Idle,
    Checking,
    UpToDate,
    /// A newer release this installation does not install itself; `page` is its page.
    Available { version: String, page: String },
    /// A newer release this installation can install, waiting for the user to say so.
    Offered { version: String, page: String },
    /// The newer release is the version the user skipped.
    Skipped { version: String, page: String },
    Downloading { version: String },
    /// Installed (AppImage, app bundle) or installed when the editor ends (Windows).
    Ready { version: String, page: String },
    /// The disk image could not replace the app bundles (`error`): `file` waits for the
    /// user to install it by hand ([`Updater::open_download`]).
    Downloaded { version: String, page: String, file: PathBuf, error: String },
    /// The check or the installation failed; `page` of the release if it was found.
    Failed { error: String, page: String },
}

/// What the thread of the update hands over.
#[derive(Default)]
struct Shared {
    state: State,
    /// The downloaded Windows setup.
    setup: Option<PathBuf>,
}

pub struct Updater {
    install: Install,
    shared: Arc<Mutex<Shared>>,
    /// The state `poll` returned last.
    seen: State,
    /// The user asked for the check (every outcome is shown, not only news).
    pub manual: bool,
    /// The editor starts again after the update (when it ends).
    pub restart: bool,
    /// The downloaded Windows setup does not run when the editor ends this time.
    pub hold: bool,
}

impl Default for Updater {
    fn default() -> Self {
        Updater { install: Install::detect(), shared: Arc::default(), seen: State::Idle, manual: false, restart: false, hold: false }
    }
}

/// Updates need a computer of their own (not the browser, whose page is updated with
/// the server).
pub fn supported() -> bool {
    openecraft_ui::io::has_file_system()
}

/// The check at start is not switched off for this computer by [`DISABLE_VAR`].
pub fn allowed_at_start() -> bool {
    std::env::var_os(DISABLE_VAR).is_none()
}

/// The settings file of the installation (roadmap F01.1): on macOS in
/// `/Library/Application Support/OpenECraft` (a file inside the signed app bundle would break
/// its seal and go with the next update), else beside the program, on Linux also in
/// `/etc/openecraft` (packages of a distribution keep the program in `/usr/bin`); an AppImage
/// looks beside the `.AppImage` file, not in the folder it is mounted at. Its
/// `"update_check"` switches the check at start off (`false`) or on (`true`) for every user
/// of the installation, whatever Settings › Updates says; [`DISABLE_VAR`] still wins. The
/// Flatpak and the Snap see neither place.
pub const INSTALL_FILE: &str = "installation.json";

/// What the settings file of the installation says about the check at start.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Installation {
    /// `None`: the file says nothing (or there is none, or it cannot be read), Settings ›
    /// Updates decides.
    pub update_check: Option<bool>,
    /// The file that was read.
    pub file: Option<PathBuf>,
    /// Why the file could not be read (English, technical): it switches nothing.
    pub error: Option<String>,
    /// The value of `update_check` the file has that OpenECraft does not know: it switches
    /// nothing.
    pub bad_value: Option<String>,
    /// The keys of the file OpenECraft does not know (a misspelt `update_check`, say).
    pub unknown: Vec<String>,
}

impl Installation {
    /// The settings file of this installation, read once.
    pub fn get() -> &'static Installation {
        static READ: std::sync::OnceLock<Installation> = std::sync::OnceLock::new();
        READ.get_or_init(|| match std::env::current_exe() {
            Ok(exe) => {
                let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
                let appimage = var("APPIMAGE").zip(var("APPDIR"));
                Installation::read(&install_files(std::env::consts::OS, &exe, appimage.as_ref().map(|(a, d)| (a.as_path(), d.as_path()))))
            }
            Err(_) => Installation::default(),
        })
    }

    /// The first of `files` that is there decides; one that cannot be read switches nothing,
    /// stops the search and is kept with its error.
    fn read(files: &[PathBuf]) -> Installation {
        for file in files {
            let read = match std::fs::read(file) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => Err(Unread::Error(e.to_string())),
                Ok(bytes) => decode_text(&bytes).map_err(Unread::Error).and_then(|text| parse_installation(&text)),
            };
            let mut found = Installation { file: Some(file.clone()), ..Default::default() };
            match read {
                Ok((update_check, unknown)) => {
                    if !unknown.is_empty() {
                        log::warn!("{}: unknown keys {}", file.display(), unknown.join(", "));
                    }
                    found.update_check = update_check;
                    found.unknown = unknown;
                }
                Err(Unread::Error(e)) => {
                    log::warn!("{}: {e}", file.display());
                    found.error = Some(e);
                }
                Err(Unread::BadValue(v, unknown)) => {
                    log::warn!("{}: update_check must be true or false, not {v}", file.display());
                    found.bad_value = Some(v);
                    found.unknown = unknown;
                }
            }
            return found;
        }
        Installation::default()
    }
}

/// The places of [`INSTALL_FILE`] for the program `exe` on `os`, the first one found counts.
/// `appimage`: `$APPIMAGE` and `$APPDIR` on Linux; the `.AppImage` file counts when `exe`
/// runs from its read-only mount `$APPDIR` (another program started from an AppImage
/// inherits both).
fn install_files(os: &str, exe: &Path, appimage: Option<(&Path, &Path)>) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if os == "macos" {
        files.push(Path::new("/Library/Application Support/OpenECraft").join(INSTALL_FILE));
    }
    let program = match appimage {
        Some((file, mount)) if os == "linux" && exe.starts_with(mount) => file,
        _ => exe,
    };
    files.extend(program.parent().map(|d| d.join(INSTALL_FILE)));
    if os == "linux" {
        files.push(Path::new("/etc/openecraft").join(INSTALL_FILE));
    }
    files
}

/// The text of a settings file of the installation: UTF-8 with or without a byte order
/// mark, or UTF-16 with one (Windows PowerShell 5.1 and Notepad's "Unicode" write that).
pub fn decode_text(bytes: &[u8]) -> Result<String, String> {
    let utf16 = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let units = rest.chunks(2).map(|c| unit([c[0], *c.get(1).unwrap_or(&0)]));
        char::decode_utf16(units).collect::<Result<String, _>>().map_err(|e| format!("not UTF-16: {e}"))
    };
    match bytes {
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] | rest => String::from_utf8(rest.to_vec()).map_err(|e| format!("not UTF-8: {e}")),
    }
}

/// Why a settings file of the installation switches nothing.
#[derive(Clone, Debug, PartialEq)]
pub enum Unread {
    /// It cannot be read, decoded or parsed (English, technical).
    Error(String),
    /// Its `update_check` has a value OpenECraft does not know (the value as JSON), with the
    /// keys it does not know.
    BadValue(String, Vec<String>),
}

/// The `"update_check"` of a settings file of the installation (`None` without it) and the
/// keys the file has that OpenECraft does not know. Its value is `true`, `yes`, `1`, `on`,
/// `x` or `false`, `no`, `0`, `off` in any case, as JSON text, boolean or number. Errors
/// are English (logged, shown as detail).
pub fn parse_installation(text: &str) -> Result<(Option<bool>, Vec<String>), Unread> {
    let map: serde_json::Map<String, serde_json::Value> = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| Unread::Error(format!("not a settings file: {e}")))?;
    let unknown: Vec<String> = map.keys().filter(|k| *k != "update_check").cloned().collect();
    let word = |w: &str| match w.trim().to_lowercase().as_str() {
        "true" | "yes" | "1" | "on" | "x" => Some(true),
        "false" | "no" | "0" | "off" => Some(false),
        _ => None,
    };
    let value = match map.get("update_check") {
        None | Some(serde_json::Value::Null) => return Ok((None, unknown)),
        Some(serde_json::Value::Bool(b)) => Some(*b),
        Some(serde_json::Value::String(s)) => word(s),
        Some(serde_json::Value::Number(n)) => word(&n.to_string()),
        Some(_) => None,
    };
    let value = value.ok_or_else(|| Unread::BadValue(map["update_check"].to_string(), unknown.clone()))?;
    Ok((Some(value), unknown))
}

/// The policy of the check when the editor starts, `None` for no check: [`DISABLE_VAR`]
/// (`env_off`) and an installation file that switches it off win; one that switches it on
/// looks even with updates off in Settings › Updates, which then acts like *Tell me of new
/// releases* (a release is offered, not installed on its own).
pub fn at_start(policy: Policy, installation: Option<bool>, env_off: bool) -> Option<Policy> {
    match (env_off, installation) {
        (true, _) | (false, Some(false)) => None,
        (false, Some(true)) => Some(if policy == Policy::Off { Policy::Ask } else { policy }),
        (false, None) => policy.looks_at_start().then_some(policy),
    }
}

/// [`at_start`] for this computer and installation.
pub fn policy_at_start(policy: Policy) -> Option<Policy> {
    at_start(policy, Installation::get().update_check, !allowed_at_start())
}

impl Updater {
    pub fn state(&self) -> State {
        self.shared.lock().map(|s| s.state.clone()).unwrap_or_default()
    }

    pub fn install(&self) -> &Install {
        &self.install
    }

    pub fn busy(&self) -> bool {
        matches!(self.state(), State::Checking | State::Downloading { .. })
    }

    /// The version of a new release the user can skip: one offered or only told of, or
    /// a Windows setup that waits for the end of the editor (AppImages and app bundles
    /// are replaced at once).
    pub fn skippable(&self) -> Option<String> {
        match self.state() {
            State::Offered { version, .. } | State::Available { version, .. } | State::Downloaded { version, .. } => Some(version),
            State::Ready { version, .. } if matches!(self.install, Install::WindowsSetup(_)) => Some(version),
            _ => None,
        }
    }

    /// A downloaded Windows setup that will run when the editor ends.
    pub fn postponable(&self) -> bool {
        !self.hold && matches!(self.install, Install::WindowsSetup(_)) && matches!(self.state(), State::Ready { .. })
    }

    /// Passes over the release of `version`: a Windows setup waiting for the end of the
    /// editor does not run.
    pub fn skip(&mut self, version: &str) {
        self.hold = true;
        if let Ok(mut s) = self.shared.lock() {
            let page = match &s.state {
                State::Offered { page, .. } | State::Available { page, .. } | State::Ready { page, .. } | State::Downloaded { page, .. } => page.clone(),
                _ => String::new(),
            };
            s.state = State::Skipped { version: version.to_string(), page };
            s.setup = None;
        }
    }

    /// Opens the disk image macOS did not let install: the Finder shows the new app
    /// beside a link to Applications.
    pub fn open_download(&self) -> Result<(), String> {
        let State::Downloaded { file, .. } = self.state() else { return Ok(()) };
        Command::new("open").arg(&file).spawn().map(drop).map_err(|e| io_error(&file, e))
    }

    /// Looks for an update in the background; false if one is being looked for or is
    /// ready already (or updates are not supported here).
    pub fn start(&mut self, ctx: &egui::Context, manual: bool, wish: Wish) -> bool {
        if !supported() || self.busy() || matches!(self.state(), State::Ready { .. }) {
            return false;
        }
        let Some(current) = Version::parse(env!("CARGO_PKG_VERSION")) else { return false };
        self.manual = manual;
        if let Ok(mut s) = self.shared.lock() {
            s.state = State::Checking;
        }
        let (install, shared, ctx) = (self.install.clone(), self.shared.clone(), ctx.clone());
        std::thread::spawn(move || {
            let report = |state: State| {
                if let Ok(mut s) = shared.lock() {
                    s.state = state;
                }
                ctx.request_repaint();
            };
            let (state, setup) = run(&install, &current, &wish, &fetch, &staging_dir(), &report);
            if let State::Failed { error, .. } = &state {
                log::info!("update: {error}");
            }
            if let Ok(mut s) = shared.lock() {
                s.setup = setup;
            }
            report(state);
        });
        true
    }

    /// The state when it changed since the last call.
    pub fn poll(&mut self) -> Option<State> {
        let now = self.state();
        (now != self.seen).then(|| {
            self.seen = now.clone();
            now
        })
    }

    /// The end of the editor: runs the downloaded Windows setup and starts the updated
    /// editor again if asked to.
    pub fn finish(&mut self) {
        if self.hold {
            return;
        }
        let Ok(shared) = self.shared.lock() else { return };
        if !matches!(shared.state, State::Ready { .. }) {
            return;
        }
        let started = match (&self.install, &shared.setup) {
            (Install::WindowsSetup(_), Some(setup)) => setup_command(setup, self.restart).spawn(),
            (Install::AppImage(path), _) if self.restart => Command::new(path).spawn(),
            (Install::MacBundle(bundle), _) if self.restart => Command::new("open").arg("-n").arg(bundle).spawn(),
            _ => return,
        };
        if let Err(e) = started {
            log::warn!("update: {e}");
        }
    }
}

/// The silent run of the downloaded setup; its log `setup.log` stays beside it (removed
/// with the download once the update is installed).
fn setup_command(setup: &Path, restart: bool) -> Command {
    let mut cmd = Command::new(setup);
    cmd.args(SETUP_ARGS);
    let mut log = std::ffi::OsString::from("/LOG=");
    log.push(setup.with_file_name("setup.log"));
    cmd.arg(log);
    if restart {
        // `[Run]` of `installer/windows/openecraft.iss`.
        cmd.arg("/RESTART=1");
    }
    cmd
}

/// Where downloads wait to be installed.
fn staging_dir() -> PathBuf {
    std::env::temp_dir().join("openecraft-update")
}

/// Sends a request and waits for the answer (on the thread of the update). What it
/// downloads is run: certificates the user trusted do not count.
fn fetch(request: &ehttp::Request) -> ehttp::Result<ehttp::Response> {
    let (tx, rx) = std::sync::mpsc::channel();
    openecraft_client::fetch_public(request.clone(), move |r| {
        let _ = tx.send(r);
    });
    rx.recv().unwrap_or_else(|_| Err(tr("no answer").to_string()))
}

type Fetch<'a> = &'a dyn Fn(&ehttp::Request) -> ehttp::Result<ehttp::Response>;

/// Looks for a release newer than `current` and installs it (or only offers it, as
/// `wish` says). `report` gets the states on the way; returns the final state and the
/// Windows setup to run.
fn run(install: &Install, current: &Version, wish: &Wish, fetch: Fetch, staging: &Path, report: &dyn Fn(State)) -> (State, Option<PathBuf>) {
    let release = match update::latest(update::REPOSITORY).run(fetch) {
        Ok(Some(release)) => release,
        Ok(None) => return (State::UpToDate, None),
        Err(error) => return (State::Failed { error, page: String::new() }, None),
    };
    let page = release.html_url.clone();
    let Some(version) = release.version().filter(|_| release.is_newer_than(current)) else {
        // Setups of earlier updates are not needed any more.
        let _ = std::fs::remove_dir_all(staging);
        return (State::UpToDate, None);
    };
    if !wish.skip.is_empty() && version.to_string() == wish.skip {
        let _ = std::fs::remove_dir_all(staging);
        return (State::Skipped { version: version.to_string(), page }, None);
    }
    let available = State::Available { version: version.to_string(), page: page.clone() };
    let Some(package) = install.package() else { return (available, None) };
    let file = package.file_name(&version, std::env::consts::ARCH);
    let (Some(asset), Some(sums)) = (release.asset(&file), release.asset(update::SUMS)) else {
        // The release lacks the file of this installation: only tell.
        return (available, None);
    };
    if wish.offer_only {
        return (State::Offered { version: version.to_string(), page }, None);
    }
    report(State::Downloading { version: version.to_string() });
    let downloaded = (|| {
        let sums = update::download(sums).run(fetch)?;
        let sums = String::from_utf8_lossy(&sums);
        // A download of an earlier start that waited for the end of the editor or was
        // not installed.
        let kept = std::fs::read(staging.join(&file)).ok().filter(|b| update::verify(b, &sums, &file).is_ok());
        let bytes = match kept {
            Some(bytes) => bytes,
            None => update::download(asset).run(fetch)?,
        };
        update::verify(&bytes, &sums, &file)?;
        Ok(bytes)
    })();
    let bytes = match downloaded {
        Ok(bytes) => bytes,
        Err(error) => return (State::Failed { error, page }, None),
    };
    match install.apply(&bytes, &file, staging) {
        Ok(setup) => (State::Ready { version: version.to_string(), page }, setup),
        Err(error) if matches!(install, Install::MacBundle(_)) && staging.join(&file).is_file() => {
            (State::Downloaded { version: version.to_string(), page, file: staging.join(&file), error }, None)
        }
        Err(error) => (State::Failed { error, page }, None),
    }
}

fn io_error(path: &Path, e: std::io::Error) -> String {
    format!("{}: {e}", path.display())
}

/// Saves `bytes` as `staging/file`.
fn save(staging: &Path, file: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    std::fs::create_dir_all(staging).map_err(|e| io_error(staging, e))?;
    let path = staging.join(file);
    std::fs::write(&path, bytes).map_err(|e| io_error(&path, e))?;
    Ok(path)
}

/// Writes `bytes` next to `path` and moves them over it: a running program keeps
/// its old file.
fn replace_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut new = path.as_os_str().to_owned();
    new.push(".download");
    let new = PathBuf::from(new);
    std::fs::write(&new, bytes).map_err(|e| io_error(&new, e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755)).map_err(|e| io_error(&new, e))?;
    }
    std::fs::rename(&new, path).map_err(|e| {
        let _ = std::fs::remove_file(&new);
        io_error(path, e)
    })
}

/// Mounts the disk image and replaces the editor's bundle and the other bundles of the
/// image installed next to it (the parts manager).
fn install_disk_image(dmg: &Path, bundle: &Path, staging: &Path) -> Result<(), String> {
    let volume = staging.join("volume");
    std::fs::create_dir_all(&volume).map_err(|e| io_error(&volume, e))?;
    tool(Command::new("hdiutil").args(["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint"]).arg(&volume).arg(dmg))?;
    let done = replace_bundles(&volume, bundle);
    let _ = tool(Command::new("hdiutil").arg("detach").arg(&volume).arg("-quiet"));
    done
}

fn replace_bundles(volume: &Path, bundle: &Path) -> Result<(), String> {
    let dir = bundle.parent().ok_or_else(|| bundle.display().to_string())?;
    let mut editor = false;
    for entry in std::fs::read_dir(volume).map_err(|e| io_error(volume, e))?.flatten() {
        let source = entry.path();
        let is_bundle = source.extension().is_some_and(|e| e == "app") && entry.file_type().is_ok_and(|t| t.is_dir());
        let target = dir.join(entry.file_name());
        if is_bundle && (target == bundle || target.exists()) {
            let new = sibling(&target, "new");
            let _ = std::fs::remove_dir_all(&new);
            // `ditto` keeps the signature, links and attributes of the bundle.
            tool(Command::new("ditto").arg(&source).arg(&new))?;
            swap_in(&new, &target).inspect_err(|_| {
                let _ = std::fs::remove_dir_all(&new);
            })?;
            editor |= target == bundle;
        }
    }
    if editor {
        Ok(())
    } else {
        Err(tr_fmt!("{} is not in the disk image", bundle.file_name().unwrap_or_default().to_string_lossy()))
    }
}

/// `.<name>.<suffix>` next to `path`.
fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!(".{name}.{suffix}"))
}

/// Puts the folder `new` in the place of `target`; the old one is removed (or put back
/// if the move fails).
fn swap_in(new: &Path, target: &Path) -> Result<(), String> {
    let old = sibling(target, "old");
    let _ = std::fs::remove_dir_all(&old);
    std::fs::rename(target, &old).map_err(|e| move_error(target, e))?;
    if let Err(e) = std::fs::rename(new, target) {
        let _ = std::fs::rename(&old, target);
        return Err(move_error(target, e));
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(())
}

/// A bundle that could not be moved; EPERM is the App Management protection of macOS
/// (13 and later), which keeps apps from changing other apps unless the user allows it.
fn move_error(path: &Path, e: std::io::Error) -> String {
    const EPERM: i32 = 1;
    if e.raw_os_error() == Some(EPERM) {
        tr_fmt!("macOS does not let OpenECraft replace {}: allow OpenECraft in System Settings › Privacy & Security › App Management, or install the downloaded version by hand", path.display())
    } else {
        io_error(path, e)
    }
}

/// Runs a program of the system; its error output if it fails.
fn tool(cmd: &mut Command) -> Result<(), String> {
    let program = cmd.get_program().to_string_lossy().to_string();
    let out = cmd.output().map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("{program}: {}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

#[cfg(test)]
mod tests;
