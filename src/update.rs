//! New versions, downloaded quietly from GitHub Releases and put in place on the next restart.
//!
//! Every release is signed with a key that never leaves the computer it is made on. Anything that
//! isn't signed with it is refused, whoever uploaded it.

use rune_update::config::UpdaterConfig;
use rune_update::engine::UpdateEngine;
use rune_update::feed::{Feed, GitHubReleasesFeed};
use rune_update::hooks::UpdateHooks;
use rune_update::machine::View;
use rune_update::platform::Platform;
use rune_update::service::UpdaterService;
use rune_update::store::{FileUpdateStore, UpdateStore};
use rune_update::transport::UreqTransport;
use rune_update::trust::{MacTeamPolicy, SignatureMode, TrustPolicy, WindowsPublisherPolicy};
use std::path::PathBuf;
use std::sync::Arc;

/// Where finished versions are published. This one is public; the source code is not.
pub const OWNER: &str = "vikramcse";
pub const REPO: &str = "edithelp-downloads";
/// The public half of the signing key.
const KEY: [u8; 32] = [99, 201, 24, 81, 214, 139, 183, 159, 176, 195, 70, 234, 179, 229, 41, 240, 79, 220, 135, 196, 64, 199, 89, 37, 54, 145, 13, 120, 134, 196, 172, 55];
/// The Apple team that signs the Mac app.
const TEAM: &str = "S8K47QJTH5";

/// `EDITHELP_VERSION` is only for trying updates out; see scripts/try-update.sh.
pub const VERSION: &str = match option_env!("EDITHELP_VERSION") { Some(v) => v, None => env!("CARGO_PKG_VERSION") };

/// Keeps a short diary, for the day something goes wrong on somebody else's computer.
struct Diary(PathBuf);

impl UpdateHooks for Diary {
    fn on_log(&self, bad: bool, words: &str) {
        use std::io::Write;
        let big = self.0.metadata().is_ok_and(|m| m.len() > 200_000);
        let f = std::fs::OpenOptions::new().create(true).write(true).append(!big).truncate(big).open(&self.0);
        let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        if let Ok(mut f) = f { let _ = writeln!(f, "{when} {}{words}", if bad { "PROBLEM " } else { "" }); }
    }
}

pub struct Updates(UpdaterService);

fn config(folder: PathBuf) -> UpdaterConfig {
    let mut c = UpdaterConfig::new("Edithelp", VERSION).with_updates_dir(folder);
    c.check_interval = std::time::Duration::from_secs(4 * 3600);
    #[cfg(debug_assertions)]
    { c.auto_install_on_ready = std::env::var_os("EDITHELP_FEED").is_some(); }
    c.trust = TrustPolicy {
        ed25519_public_keys: vec![key()],
        signature_mode: SignatureMode::Required,
        enforce_monotonic_sequence: true,
        mac_team: MacTeamPolicy::apple_development(TEAM),
        // There is no paid Windows certificate; the signature above is what counts.
        windows_publisher: WindowsPublisherPolicy::Disabled,
    };
    c
}

fn key() -> [u8; 32] {
    #[cfg(debug_assertions)]
    if let Some(k) = std::env::var("EDITHELP_KEY").ok().filter(|k| k.len() == 64) {
        return std::array::from_fn(|i| u8::from_str_radix(&k[i * 2..i * 2 + 2], 16).unwrap_or(0));
    }
    KEY
}

fn feed() -> Arc<dyn Feed> {
    // For trying an update out on this computer, before anything is published.
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("EDITHELP_FEED") { return Arc::new(rune_update::feed::StaticJsonFeed::new(url)); }
    Arc::new(GitHubReleasesFeed::latest_download(OWNER, REPO))
}

fn platform(c: UpdaterConfig, store: Arc<dyn UpdateStore>, hooks: Arc<dyn UpdateHooks>) -> Option<Arc<dyn Platform>> {
    let exe = std::env::current_exe().ok()?;
    let engine = Arc::new(UpdateEngine::new(c.clone(), feed(), Arc::new(UreqTransport::new()), store));
    #[cfg(target_os = "macos")]
    return rune_update::macos::MacPlatform::with_engine(&exe, c, Default::default(), engine, hooks).map(|p| Arc::new(p) as Arc<dyn Platform>);
    #[cfg(windows)]
    {
        let _ = c;
        // Only the installed app updates itself, never one run from an unzipped folder or a build.
        if !exe.with_file_name(rune_update::win_install::RECEIPT).is_file() { return None; }
        let opts = rune_update::windows::WindowsOptions { product: Some(product()), ..Default::default() };
        rune_update::windows::WindowsPlatform::with_engine(&exe, engine, Some(hooks), opts).map(|p| p as Arc<dyn Platform>)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    { let _ = (exe, engine, c, hooks); None }
}

#[cfg(windows)]
fn product() -> rune_update::win_install::ProductSpec {
    let exe = std::env::current_exe().ok().and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned())).unwrap_or_else(|| "Edithelp.exe".into());
    rune_update::win_install::ProductSpec::new("Edithelp", "app.edithelp", exe, VERSION)
}

impl Updates {
    pub fn start(data: &std::path::Path, waker: rune::Waker) -> Updates {
        let c = config(data.join("updates"));
        let store: Arc<dyn UpdateStore> = Arc::new(FileUpdateStore::new(data.join("updates/state.json")));
        let _ = std::fs::create_dir_all(data.join("updates"));
        let hooks: Arc<dyn UpdateHooks> = Arc::new(Diary(data.join("updates/diary.txt")));
        let (c2, s2, h2) = (c.clone(), store.clone(), hooks.clone());
        Updates(UpdaterService::start(&c, Box::new(move || platform(c2, s2, h2)), Some(store), Some(hooks), None, Some(waker)))
    }
    /// True when something changed.
    pub fn poll(&mut self) -> bool { self.0.poll() }
    /// The version that is downloaded, checked and waiting for a restart.
    pub fn ready(&self) -> Option<String> {
        match &self.0.snapshot().state { View::Ready(v) => Some(v.clone()), _ => None }
    }
    pub fn restart(&mut self) { self.0.install(); }
    /// The new version is waiting for this one to close.
    pub fn quit_now(&mut self) -> bool {
        // Everything is saved before asking, so there is nothing to object to.
        if let Some(n) = self.0.pending_quit_consent() { self.0.approve_quit(n); self.0.poll(); }
        self.0.take_handoff_quit()
    }
    pub fn failed(&mut self) -> bool { self.0.take_apply_error().is_some() }
}

/// The app is also its own installer and its own update helper. Those runs never come back.
pub fn helper_if_asked() {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("edithelp {VERSION} (stable)");
        std::process::exit(0);
    }
    let c = rune_update::apply::ApplyHostConfig::new(|| Some(crate::app::data_dir()));
    #[cfg(windows)]
    let c = c.with_windows(|| rune_update::windows::supervisor::SupervisorConfig { product: Some(product()), ..Default::default() });
    rune_update::apply::run_if_asked_with(c);
}
