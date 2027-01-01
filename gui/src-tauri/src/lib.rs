//! The window's shell: it opens the window, and does for the page what the
//! page asks, with the core (`gui/core`).
//!
//! The page names no file to be read, written or run. Every path that is
//! acted on was either chosen by the person in the system's own dialog,
//! dropped by them on the window, or made up here; the page is shown such
//! paths and may hand them back, and one it was not shown is refused:
//!
//! - the two programs are where they are found, or where the person chose
//!   in a dialog here (`choose_program`); the page cannot name one;
//! - the models are files the person chose in a dialog here, kept in this
//!   shell's catalog (`models.json`) with what kind of model each is, as
//!   read from the file itself (`add_models`); each file is then read whole
//!   once, behind the page's back, by the program that packs runs, so that a
//!   run made of it names it by its SHA-256 without reading it again
//!   (`reckon_models`);
//! - a model's file is brought from the network only by the program that
//!   does that (`pscript fetch`), under the fetch policy kept beside this
//!   shell's own files (`fetch.toml`), which this shell reads and never
//!   writes; the page gives an address and a SHA-256 and names no file,
//!   and the person is asked here, in this shell's own words, whether
//!   that host and file are to be fetched, before anything is: the file
//!   goes into this shell's own directory of models and is added to the
//!   catalog as any file is, by what it is found to be (`fetch_model`);
//! - a run is made where this shell suggested or the person chose, from
//!   models of the catalog (`make_run`);
//! - files are put into a run from a dialog here (`add_files`) or from what
//!   the system says was dropped on the window (`put_dropped`); words the
//!   person wrote on the page are put in as a text file this shell names
//!   (`put_note`): the page gives those without the person choosing
//!   anything in a dialog, so they are bounded in length and in how
//!   often, and the kernel marks them, as every file, as come from outside;
//! - a run is opened by its directory, which the page does name, and only
//!   if this shell made that run: the runs made are kept here, in
//!   `runs.json` beside `programs.json`, and not on the page's word. A
//!   directory is worked with only once it has been opened so: it has a
//!   `run.json` that reads as a run's description, and every place that
//!   names is truly under it (`control::places`). What is read or
//!   written afterwards is under it: the two files a run looks for, files
//!   put in, texts written out, each named by its name alone.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use pscript_gui_core::control::{self, Held, Places};
use pscript_gui_core::fetch::{self as core_fetch, Fetching, Policy};
use pscript_gui_core::files::{self as core_files, Listed, Text};
use pscript_gui_core::held::{self as core_held, Answer};
use pscript_gui_core::make::{self as core_make, Profile, Wanted};
use pscript_gui_core::models::{self as core_models, Model};
use pscript_gui_core::rules::{self as core_rules, Rules};
use pscript_gui_core::run::{self as core_run, Told};
use pscript_gui_core::tools::{self as core_tools, Tools};
use pscript_gui_core::Failed;
use serde::{Deserialize, Serialize};
use tauri::{DragDropEvent, Emitter, Manager, RunEvent, WebviewEvent, WindowEvent};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, MessageDialogButtons, MessageDialogKind};

/// Where the two programs were said to be, kept from one start to the next.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Said {
    pscript: Option<PathBuf>,
    pscript_run: Option<PathBuf>,
}

/// How many times in a minute words written on the page are put into runs.
const NOTES_A_MINUTE: usize = 30;

#[derive(Default)]
struct Shell {
    said: Mutex<Said>,
    /// Paths this shell handed to the page: chosen in a dialog here, or suggested here.
    offered: Mutex<HashSet<PathBuf>>,
    /// The models the person added, with what each is: kept in `models.json`.
    models: Mutex<Vec<Model>>,
    /// Whether models' files are being read whole now, to find what each is: one reader at a time.
    reckoning: Mutex<bool>,
    /// The files whose reading whole failed since the window was opened, each as it was
    /// then (by when it was written): not tried again until it is written again.
    unread: Mutex<HashSet<(PathBuf, String)>>,
    /// The runs this shell made, on this day or an earlier one: kept in `runs.json`.
    made: Mutex<HashSet<PathBuf>>,
    /// The runs that are going on.
    going: Mutex<HashSet<PathBuf>>,
    /// The fetch that is going on, if one is: one at a time.
    fetching: Mutex<Fetch>,
    /// Held while the program is asked what the fetch policy allows: one asking at a time.
    asking_policy: Mutex<()>,
    /// Held while the program is asked what a run holds, or answers it: one asking at a time.
    asking_held: Mutex<()>,
    /// Held while the program is asked what a run's policy lets.
    asking_rules: Mutex<()>,
    /// When words written on the page were last put into a run: no more than so many a minute.
    notes: Mutex<Vec<Instant>>,
    /// What was last dropped on the window, as the system said it, and when.
    dropped: Mutex<Option<(Instant, Vec<PathBuf>)>>,
    /// Whether the window is closing because the person said to, with runs going on.
    closing: Mutex<bool>,
    /// When the person was last asked whether to close with runs going on or a model being fetched.
    close_asked: Mutex<Option<Instant>>,
}

/// What the window may fetch from the network, and whether it is fetching.
#[derive(Serialize)]
struct FetchState {
    /// Where the fetch policy is looked for. Whoever keeps the machine writes it; nothing here does.
    file: String,
    /// What it allows; none if there is no such file.
    policy: Option<Policy>,
    /// Where what is fetched is kept.
    to: String,
    going: bool,
}

/// Why the window does not close without a word: what would be cut short if it did.
#[derive(Clone, Serialize)]
struct CloseAsked {
    /// How many runs are going on.
    runs: usize,
    /// Whether a model is being fetched.
    fetching: bool,
}

/// Where a fetch stands. It is being begun from the moment the page asks for it, so that it
/// can be stopped before the program is started as well as after.
#[derive(Default)]
enum Fetch {
    #[default]
    Idle,
    Beginning {
        stop_asked: bool,
    },
    Going(Fetching),
}

/// What a fetch tells, with the catalog as it is once a file was fetched and added to it.
#[derive(Clone, Serialize)]
struct FetchCarried {
    told: core_fetch::Told,
    models: Option<Catalog>,
    /// Why what was fetched is not in the catalog, if it is not.
    not_added: Option<String>,
}

/// What a run tells, with which run it is.
#[derive(Clone, Serialize)]
struct Carried {
    directory: String,
    told: Told,
}

#[derive(Serialize)]
struct Opened {
    places: Places,
    held: Held,
}

/// The catalog after files were added to it, and why any of them was not.
#[derive(Serialize)]
struct Added {
    catalog: Catalog,
    refused: Vec<String>,
}

#[derive(Serialize)]
struct Files {
    into: Vec<Listed>,
    out: Vec<Listed>,
}

fn spoilt(what: &'static str) -> Failed {
    Failed::new(
        what,
        "the window's own state is spoilt: close it and open it again",
    )
}

/// A file of this shell's own, kept from one start to the next.
fn kept(app: &tauri::AppHandle, name: &str) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|dir| dir.join(name))
}

fn read_kept<T: serde::de::DeserializeOwned + Default>(app: &tauri::AppHandle, name: &str) -> T {
    kept(app, name)
        .and_then(|file| std::fs::read_to_string(file).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Written beside the file and put in its place whole: whoever reads it, and a window that
/// is closed in the middle of it, finds the file as it was or as it is to be.
fn write_kept<T: Serialize>(app: &tauri::AppHandle, name: &str, what: &T) {
    static WRITTEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let Some(file) = kept(app, name) else { return };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let Ok(text) = serde_json::to_string(what) else {
        return;
    };
    let nth = WRITTEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let beside = file.with_file_name(format!("{name}.{}.{nth}.part", std::process::id()));
    if std::fs::write(&beside, text).is_err() || std::fs::rename(&beside, &file).is_err() {
        let _ = std::fs::remove_file(&beside);
    }
}

/// The catalog as it stands, and which of its states this is: each change of it has a
/// higher number than the one before, so that whoever is told two of them out of turn can
/// tell which is the later.
#[derive(Clone, Serialize)]
struct Catalog {
    rev: u64,
    models: Vec<Model>,
}

/// The catalog was changed, or looked at anew: it is kept, numbered, and given as it now
/// stands. Called with the catalog held, so that what is kept and what is told are of the
/// same state and in the same order.
fn catalog_now(app: &tauri::AppHandle, models: &[Model]) -> Catalog {
    static REV: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    write_kept(app, "models.json", &models);
    Catalog {
        rev: REV.fetch_add(1, std::sync::atomic::Ordering::SeqCst),
        models: models.to_vec(),
    }
}

fn write_said(app: &tauri::AppHandle, said: &Said) {
    write_kept(app, "programs.json", said);
}

fn said(app: &tauri::AppHandle) -> Said {
    app.state::<Shell>()
        .said
        .lock()
        .map(|said| said.clone())
        .unwrap_or_default()
}

/// Where the programs are that the window was installed with, if it was installed with any:
/// the `bin` of a bundle among the window's own files (`tools/bundle.py`).
fn bundled(app: &tauri::AppHandle) -> Option<PathBuf> {
    let bin = app.path().resource_dir().ok()?.join("runtime").join("bin");
    // Both or neither: one of them is not paired with another from somewhere else.
    let both = ["pscript", "pscript-run"]
        .iter()
        .all(|which| core_tools::find(which, None, Some(&bin), &[]).is_some());
    both.then_some(bin)
}

/// Where one of the two programs is: where it was said to be; else among those the window
/// was installed with; else beside this program; else along `PATH`.
fn place_of(app: &tauri::AppHandle, which: &str) -> Option<PathBuf> {
    let said = said(app);
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let path = core_tools::path_of(std::env::var_os("PATH").as_deref());
    let named = if which == "pscript" {
        said.pscript
    } else {
        said.pscript_run
    };
    // What a person named is not passed over for what came with the window.
    if named.is_none() {
        let own = bundled(app);
        if let Some(found) = core_tools::find(which, None, own.as_deref(), &[]) {
            return Some(found);
        }
    }
    core_tools::find(which, named.as_deref(), beside.as_deref(), &path)
}

/// Both programs, and what the first says it is: asked only when the page asks which there are.
fn found(app: &tauri::AppHandle) -> Tools {
    let pscript = place_of(app, "pscript");
    let version = pscript
        .as_deref()
        .and_then(|file| core_tools::version(file).ok());
    Tools {
        pscript,
        pscript_run: place_of(app, "pscript-run"),
        version,
    }
}

fn program(app: &tauri::AppHandle, which: &'static str) -> Result<PathBuf, Failed> {
    place_of(app, which)
        .ok_or_else(|| Failed::new("tools", format!("the program {which} was not found")))
}

/// A path handed to the page is remembered, so that it is known again when it is handed back.
fn offer(app: &tauri::AppHandle, path: PathBuf) -> String {
    let shown = path.to_string_lossy().into_owned();
    if let Ok(mut offered) = app.state::<Shell>().offered.lock() {
        offered.insert(path);
    }
    shown
}

fn was_offered(app: &tauri::AppHandle, path: &Path) -> bool {
    app.state::<Shell>()
        .offered
        .lock()
        .map(|offered| offered.contains(path))
        .unwrap_or(false)
}

/// A run the page names: where it keeps what, if it is a run and this shell made it. Asked
/// anew for everything done with a run, so that what is acted on is the directory as it
/// truly is now, and one this shell's own record names.
fn run_of(app: &tauri::AppHandle, directory: &str) -> Result<Places, Failed> {
    let places = control::places(Path::new(directory))?;
    let made = app
        .state::<Shell>()
        .made
        .lock()
        .map(|made| made.contains(&places.directory))
        .unwrap_or(false);
    if !made {
        return Err(Failed::new(
            "run",
            "that run was not made in this window, and it opens only those it made",
        ));
    }
    Ok(places)
}

/// The system's own dialog for choosing a file or a folder, with what it is for said by
/// this shell, not by the page; and over the window, not behind it.
fn asking(app: &tauri::AppHandle, what: &str) -> FileDialogBuilder<tauri::Wry> {
    let dialog = app
        .dialog()
        .file()
        .set_title(format!("Palimpsests Scriptor: {what}"));
    match app.get_webview_window("main") {
        Some(window) => dialog.set_parent(&window),
        None => dialog,
    }
}

fn is_going(app: &tauri::AppHandle, run: &Path) -> bool {
    app.state::<Shell>()
        .going
        .lock()
        .map(|going| going.contains(run))
        .unwrap_or(false)
}

/// What each command does, as plain functions. They wait: for a dialog, for a program, for a
/// file to be copied. So none is run on the threads that answer the page: see `aside`.
mod now {
    use super::*;

    pub(super) fn find_tools(app: tauri::AppHandle) -> Tools {
        found(&app)
    }

    /// Ask the person where one of the two programs is. The page says which of the two, and
    /// nothing of where: a program is run from where the person chose in this dialog.
    pub(super) fn choose_program(
        app: tauri::AppHandle,
        which: String,
    ) -> Result<Option<Tools>, Failed> {
        if which != "pscript" && which != "pscript_run" {
            return Err(Failed::new("tools", "there is no such program to choose"));
        }
        let what = if which == "pscript" {
            "choose the program pscript, which makes runs"
        } else {
            "choose the program pscript-run, which carries runs out"
        };
        let Some(chosen) = asking(&app, what).blocking_pick_file() else {
            return Ok(None);
        };
        let chosen = chosen
            .into_path()
            .map_err(|error| Failed::new("tools", error.to_string()))?;
        let now = {
            let shell = app.state::<Shell>();
            let mut said = shell.said.lock().map_err(|_| spoilt("tools"))?;
            if which == "pscript" {
                said.pscript = Some(chosen);
            } else {
                said.pscript_run = Some(chosen);
            }
            said.clone()
        };
        write_said(&app, &now);
        read_again(&app);
        Ok(Some(found(&app)))
    }

    /// Forget where the programs were said to be, and look for them again.
    pub(super) fn reset_tools(app: tauri::AppHandle) -> Result<Tools, Failed> {
        {
            let shell = app.state::<Shell>();
            let mut said = shell.said.lock().map_err(|_| spoilt("tools"))?;
            *said = Said::default();
        }
        write_said(&app, &Said::default());
        read_again(&app);
        Ok(found(&app))
    }

    pub(super) fn profiles(app: tauri::AppHandle) -> Result<Vec<Profile>, Failed> {
        core_make::profiles(&program(&app, "pscript")?)
    }

    pub(super) fn suggest_place(app: tauri::AppHandle, profile: String) -> Result<String, Failed> {
        let plain = !profile.is_empty()
            && profile
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !plain {
            return Err(Failed::new("make", "that is not a profile's name"));
        }
        let under = app
            .path()
            .document_dir()
            .or_else(|_| app.path().home_dir())
            .map_err(|error| Failed::new("make", error.to_string()))?
            .join("Palimpsests Scriptor");
        Ok(offer(&app, core_make::suggest(&under, &profile)))
    }

    pub(super) fn choose_directory(app: tauri::AppHandle) -> Option<String> {
        let chosen = asking(&app, "choose a folder for a new run")
            .blocking_pick_folder()?
            .into_path()
            .ok()?;
        Some(offer(&app, chosen))
    }

    /// The catalog as it stands now: a model whose file is gone is no longer in it.
    pub(super) fn list_models(app: tauri::AppHandle) -> Result<Catalog, Failed> {
        let shell = app.state::<Shell>();
        // The files are looked at with the catalog let go of: one that is slow to read does
        // not keep everything else that needs the catalog waiting.
        let was = shell
            .models
            .lock()
            .map(|models| models.clone())
            .map_err(|_| spoilt("models"))?;
        let now = core_models::refreshed(&was);
        let now = {
            let mut models = shell.models.lock().map_err(|_| spoilt("models"))?;
            // What was added or taken out meanwhile, and what was found of a file meanwhile, stands.
            *models = core_models::merged(now, &was, std::mem::take(&mut *models));
            catalog_now(&app, &models)
        };
        reckon_models(&app);
        Ok(now)
    }

    /// The program that reads models' files may be another now: what could not be read with
    /// the one before is tried again.
    fn read_again(app: &tauri::AppHandle) {
        if let Ok(mut unread) = app.state::<Shell>().unread.lock() {
            unread.clear();
        };
        reckon_models(app);
    }

    /// Have each model's file that is not yet known by its SHA-256 read whole, one after
    /// another, away from the page: the catalog is kept and told again after each. Whoever
    /// calls this is not kept waiting.
    pub(super) fn reckon_models(app: &tauri::AppHandle) {
        {
            let shell = app.state::<Shell>();
            let mut going = shell
                .reckoning
                .lock()
                .unwrap_or_else(|spoilt| spoilt.into_inner());
            if *going {
                return;
            }
            *going = true;
        }
        /// Whatever ends the reading, it is no longer said to be going on.
        struct Going(tauri::AppHandle);
        impl Drop for Going {
            fn drop(&mut self) {
                // A lock that a failure spoilt is taken all the same: the word is still to be unsaid.
                let shell = self.0.state::<Shell>();
                let mut going = shell
                    .reckoning
                    .lock()
                    .unwrap_or_else(|spoilt| spoilt.into_inner());
                *going = false;
            }
        }
        let app = app.clone();
        std::thread::spawn(move || {
            let going = Going(app.clone());
            let shell = app.state::<Shell>();
            // The next file to read: one of the catalog's that was not tried and found wanting.
            let next = || {
                let catalog = shell.models.lock().ok()?.clone();
                let unread = shell.unread.lock().ok()?.clone();
                core_models::unreckoned(&catalog)
                    .into_iter()
                    .filter_map(|path| catalog.iter().find(|model| model.path == path))
                    .find(|model| !unread.contains(&(model.path.clone(), model.written.clone())))
                    .cloned()
            };
            // Without the program that reads them there is nothing to do, and nothing is said:
            // the page says that the program is wanting where it matters.
            while let (Some(model), Ok(pscript)) = (next(), program(&app, "pscript")) {
                match core_models::reckon(&pscript, &model) {
                    Ok(reckoned) => {
                        if let Ok(mut models) = shell.models.lock() {
                            *models = core_models::reckoned_in(
                                std::mem::take(&mut *models),
                                &model.path,
                                reckoned,
                            );
                            let _ = app.emit("models-told", catalog_now(&app, &models));
                        };
                    }
                    Err(_) => {
                        if let Ok(mut unread) = shell.unread.lock() {
                            unread.insert((model.path, model.written));
                        };
                    }
                }
            }
            drop(going);
            // A model added in the moment between the last look and the letting go.
            if next().is_some() && program(&app, "pscript").is_ok() {
                reckon_models(&app);
            }
        });
    }

    /// Ask the person for model files, and add to the catalog each that is a model. What kind
    /// each is, is read from the file here: the page says nothing of it.
    pub(super) fn add_models(app: tauri::AppHandle) -> Result<Added, Failed> {
        let chosen = asking(&app, "choose model files to add to the catalog")
            .add_filter("GGUF, whisper.cpp", &["gguf", "GGUF", "bin", "BIN"])
            .blocking_pick_files()
            .unwrap_or_default();
        let mut refused = Vec::new();
        let mut looked = Vec::new();
        for file in chosen.into_iter().filter_map(|file| file.into_path().ok()) {
            match core_models::look(&file) {
                Ok(model) => looked.push(model),
                Err(failed) => refused.push(failed.why),
            }
        }
        let now = {
            let shell = app.state::<Shell>();
            let mut models = shell.models.lock().map_err(|_| spoilt("models"))?;
            *models = looked
                .into_iter()
                .fold(std::mem::take(&mut *models), core_models::with);
            catalog_now(&app, &models)
        };
        reckon_models(&app);
        Ok(Added {
            catalog: now,
            refused,
        })
    }

    fn fetch_places(app: &tauri::AppHandle) -> Result<(PathBuf, PathBuf), Failed> {
        let policy = kept(app, "fetch.toml");
        // Not where the system carries a person's settings from one machine to another:
        // these are files of many gigabytes.
        let to = app
            .path()
            .app_local_data_dir()
            .ok()
            .map(|dir| dir.join("models"));
        policy.zip(to).ok_or_else(|| {
            Failed::new(
                "fetch",
                "this system names no directory for the window's own files",
            )
        })
    }

    /// What the policy allows, as the program reads it: asked each time, for the policy is
    /// another's to change, and by one asker at a time.
    fn fetch_policy(app: &tauri::AppHandle, file: &Path) -> Result<Option<Policy>, Failed> {
        let pscript = program(app, "pscript")?;
        let shell = app.state::<Shell>();
        let _one = shell.asking_policy.lock().map_err(|_| spoilt("policy"))?;
        core_fetch::policy(&pscript, file)
    }

    pub(super) fn fetch_state(app: tauri::AppHandle) -> Result<FetchState, Failed> {
        let (file, to) = fetch_places(&app)?;
        let policy = fetch_policy(&app, &file)?;
        let going = app
            .state::<Shell>()
            .fetching
            .lock()
            .map(|fetching| !matches!(*fetching, Fetch::Idle))
            .map_err(|_| spoilt("fetch"))?;
        Ok(FetchState {
            file: file.to_string_lossy().into_owned(),
            policy,
            to: to.to_string_lossy().into_owned(),
            going,
        })
    }

    fn fetch_idle(app: &tauri::AppHandle) {
        if let Ok(mut fetching) = app.state::<Shell>().fetching.lock() {
            *fetching = Fetch::Idle;
        }
    }

    fn fetch_ended(app: &tauri::AppHandle, stopped: bool, why: Option<String>) {
        let told = core_fetch::Told::Ended {
            well: false,
            stopped,
            why,
        };
        let carried = FetchCarried {
            told,
            models: None,
            not_added: None,
        };
        let _ = app.emit("fetch-told", carried);
    }

    /// Begin fetching a model's file. The page gives the address and the SHA-256 and nothing
    /// else; the person is asked here whether to fetch it; the program holds both against
    /// the policy, and what comes against them. Everything it comes to is told as the fetch's
    /// own events, its ending last, whether or not a program was ever started.
    pub(super) fn fetch_model(
        app: tauri::AppHandle,
        url: String,
        sha256: String,
    ) -> Result<(), Failed> {
        let wanted = core_fetch::wanted(&url, &sha256)?;
        // Claimed before anything is started: one at a time, and stoppable from now on.
        {
            let shell = app.state::<Shell>();
            let mut fetching = shell.fetching.lock().map_err(|_| spoilt("fetch"))?;
            if !matches!(*fetching, Fetch::Idle) {
                return Err(Failed::new("fetch", "a file is being fetched already"));
            }
            *fetching = Fetch::Beginning { stop_asked: false };
        }
        let begun = fetch_begin(&app, &wanted);
        if begun.is_err() {
            fetch_idle(&app);
        }
        begun
    }

    fn fetch_begin(app: &tauri::AppHandle, wanted: &core_fetch::Wanted) -> Result<(), Failed> {
        let pscript = program(app, "pscript")?;
        let (file, to) = fetch_places(app)?;
        // Asked here too, so that a window with no policy starts no program that would refuse.
        if !fetch_policy(app, &file)?.is_some_and(|policy| policy.allow) {
            return Err(Failed::new(
                "fetch",
                "the fetch policy does not allow fetching from the network",
            ));
        }
        // The person, and not the page, says that this is to be fetched: in this shell's words.
        let pinned = match &wanted.sha256 {
            Some(sha256) => format!("It is kept only if its SHA-256 is:\n{sha256}"),
            None => "No SHA-256 was given: what comes is held against nothing.".to_string(),
        };
        let asked = format!(
            "Fetch a model's file from the network?\n\nFrom the host: {}\nFile: {}\n\n{pinned}\n\n\
             The fetch policy of this computer is held to. No run reaches the network.",
            wanted.host(),
            wanted.name(),
        );
        let dialog = app
            .dialog()
            .message(asked)
            .title("Palimpsests Scriptor: fetch a model")
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::OkCancelCustom(
                "Fetch".to_string(),
                "Do not fetch".to_string(),
            ));
        let said_yes = match app.get_webview_window("main") {
            Some(window) => dialog.parent(&window),
            None => dialog,
        }
        .blocking_show();
        std::fs::create_dir_all(&to)
            .map_err(|error| Failed::new("fetch", format!("{}: {error}", to.display())))?;
        let shell = app.state::<Shell>();
        // Held until the fetch is kept here: its ending, told from its own thread, waits for
        // that, and finds it.
        let mut fetching = shell.fetching.lock().map_err(|_| spoilt("fetch"))?;
        let stop_asked = matches!(*fetching, Fetch::Beginning { stop_asked: true });
        if !said_yes || stop_asked {
            *fetching = Fetch::Idle;
            drop(fetching);
            fetch_ended(app, true, None);
            return Ok(());
        }
        let (teller, into) = (app.clone(), to.clone());
        let begun = core_fetch::begin(&pscript, &file, &to, wanted, move |told| {
            let mut carried = FetchCarried {
                told,
                models: None,
                not_added: None,
            };
            match &carried.told {
                // The file is where this shell had it put, by the name the program gave it:
                // added to the catalog as any file is, by what it is found to be.
                core_fetch::Told::Fetched { name, .. } => {
                    let only = Path::new(name).file_name().map(|name| into.join(name));
                    match only.map(|file| core_models::look(&file)) {
                        Some(Ok(model)) => {
                            let shell = teller.state::<Shell>();
                            if let Ok(mut models) = shell.models.lock() {
                                *models = core_models::with(std::mem::take(&mut *models), model);
                                carried.models = Some(catalog_now(&teller, &models));
                            };
                            reckon_models(&teller);
                        }
                        Some(Err(failed)) => carried.not_added = Some(failed.why),
                        None => carried.not_added = Some("the program named no file".into()),
                    }
                }
                // Before it is told: whoever hears that it ended may begin another at once.
                core_fetch::Told::Ended { .. } => fetch_idle(&teller),
                _ => {}
            }
            let _ = teller.emit("fetch-told", carried);
        })?;
        *fetching = Fetch::Going(begun);
        Ok(())
    }

    /// Whether a model is being fetched: the program is fetching. A fetch that is only being
    /// begun has brought nothing yet, and the person may not have agreed to it.
    pub(super) fn fetch_going(app: &tauri::AppHandle) -> bool {
        app.state::<Shell>()
            .fetching
            .lock()
            .map(|fetching| matches!(*fetching, Fetch::Going(_)))
            .unwrap_or(false)
    }

    /// The person was asked whether to close, and said to keep the window open: asked to
    /// close again, however soon, the window asks again.
    pub(super) fn keep_open(app: &tauri::AppHandle) {
        if let Ok(mut asked) = app.state::<Shell>().close_asked.lock() {
            *asked = None;
        }
    }

    /// Stop the fetch that is going on, or being begun, if one is: it leaves nothing
    /// half-written.
    pub(super) fn stop_fetch(app: &tauri::AppHandle) {
        if let Ok(mut fetching) = app.state::<Shell>().fetching.lock() {
            match &mut *fetching {
                Fetch::Idle => {}
                Fetch::Beginning { stop_asked } => *stop_asked = true,
                Fetch::Going(going) => going.stop(),
            }
        }
    }

    /// Take a model out of the catalog. Its file is not touched.
    pub(super) fn forget_model(app: tauri::AppHandle, path: String) -> Result<Catalog, Failed> {
        let shell = app.state::<Shell>();
        let mut models = shell.models.lock().map_err(|_| spoilt("models"))?;
        *models = core_models::without(std::mem::take(&mut *models), Path::new(&path));
        Ok(catalog_now(&app, &models))
    }

    pub(super) fn make_run(app: tauri::AppHandle, wanted: Wanted) -> Result<String, Failed> {
        // Where the run is made is what this shell suggested or the person chose here; each
        // model is one of the catalog's. A path the page was not shown is not acted on.
        if !was_offered(&app, &wanted.directory) {
            return Err(Failed::new(
                "make",
                "choose the folder with the button beside it",
            ));
        }
        let catalog = app
            .state::<Shell>()
            .models
            .lock()
            .map(|models| models.clone())
            .map_err(|_| spoilt("make"))?;
        // And one of the kind its place takes, as this shell read it from the file.
        use core_models::Kind;
        let places = [
            (&wanted.model, Kind::Language),
            (&wanted.vision_model, Kind::Language),
            (&wanted.mmproj, Kind::Projector),
            (&wanted.speech_model, Kind::Speech),
        ];
        let named = places
            .into_iter()
            .filter_map(|(path, kind)| path.as_ref().map(|path| (path, kind)))
            .chain(
                wanted
                    .models_for
                    .values()
                    .map(|path| (path, Kind::Language)),
            );
        for (path, kind) in named {
            let fits = catalog
                .iter()
                .any(|model| &model.path == path && model.kind == kind);
            if !fits {
                return Err(Failed::new(
                    "make",
                    "a run is made from models of the catalog, each in a place for its kind: add the model there first",
                ));
            }
        }
        // Of each model the catalog knows by its SHA-256 the program is told, and does not
        // read that file whole again; one that is not known yet it reads, and is waited for.
        let made = core_make::make(
            &program(&app, "pscript")?,
            &program(&app, "pscript-run")?,
            &wanted,
            &catalog,
        )?;
        // The run is kept by its directory as it truly is: it is by this that it is opened, on
        // this day and later ones.
        let places = control::places(&wanted.directory)?;
        let all: Vec<PathBuf> = {
            let shell = app.state::<Shell>();
            let mut runs = shell.made.lock().map_err(|_| spoilt("make"))?;
            runs.insert(places.directory);
            runs.iter().cloned().collect()
        };
        write_kept(&app, "runs.json", &all);
        Ok(made)
    }

    pub(super) fn open_run(app: tauri::AppHandle, directory: String) -> Result<Opened, Failed> {
        let places = run_of(&app, &directory)?;
        Ok(Opened {
            held: control::held(&places),
            places,
        })
    }

    pub(super) fn begin(app: tauri::AppHandle, directory: String) -> Result<(), Failed> {
        let run = run_of(&app, &directory)?.directory;
        let pscript_run = program(&app, "pscript-run")?;
        {
            let shell = app.state::<Shell>();
            let mut going = shell.going.lock().map_err(|_| spoilt("begin"))?;
            if !going.insert(run.clone()) {
                return Err(Failed::new("begin", "that run is going on already"));
            }
        }
        let (teller, ended) = (app.clone(), run.clone());
        let began = core_run::begin(&pscript_run, &run, move |told| {
            let last = matches!(told, Told::Ended { .. });
            if last {
                // Before it is told: whoever hears that it ended may begin it again at once.
                if let Ok(mut going) = teller.state::<Shell>().going.lock() {
                    going.remove(&ended);
                }
            }
            let carried = Carried {
                directory: directory.clone(),
                told,
            };
            let _ = teller.emit("run-told", carried);
        });
        if let Err(failed) = began {
            if let Ok(mut going) = app.state::<Shell>().going.lock() {
                going.remove(&run);
            }
            return Err(failed);
        }
        Ok(())
    }

    /// The places of a run that is going on: begun here, or left going by a window that is gone
    /// (its `running` file is there). A run with neither is not asked to end: the file would be
    /// there for the next. A `running` file left by a run that could not remove it is not told
    /// from one of a run going on.
    pub(super) fn going_places(
        app: &tauri::AppHandle,
        directory: &str,
        what: &'static str,
    ) -> Result<Places, Failed> {
        let places = run_of(app, directory)?;
        if !is_going(app, &places.directory) && !control::held(&places).running {
            return Err(Failed::new(what, "that run is not going on"));
        }
        Ok(places)
    }

    pub(super) fn ask_to_end(app: tauri::AppHandle, directory: String) -> Result<(), Failed> {
        control::ask_to_end(&going_places(&app, &directory, "end")?)
    }

    pub(super) fn full_stop(app: tauri::AppHandle, directory: String) -> Result<(), Failed> {
        control::full_stop(&going_places(&app, &directory, "stop")?)
    }

    /// Ask a run that goes on to let go on what is paused. A run that does not go on is
    /// not asked: the file would be there for nobody. False if one was there already.
    pub(super) fn set_going(app: tauri::AppHandle, directory: String) -> Result<bool, Failed> {
        control::set_going(&going_places(&app, &directory, "resume")?)
    }

    /// What the policy of a run made here lets: the one the run carries, as the program that
    /// makes runs reads it. Shown, and nothing is decided by it.
    pub(super) fn rules_of(app: tauri::AppHandle, directory: String) -> Result<Rules, Failed> {
        let places = run_of(&app, &directory)?;
        let pscript = place_of(&app, "pscript")
            .ok_or_else(|| Failed::new("rules", "the program pscript was not found"))?;
        // One asking at a time: a page that asks again waits for the first.
        let shell = app.state::<Shell>();
        let _one = shell.asking_rules.lock().map_err(|_| spoilt("rules"))?;
        core_rules::described(&pscript, &places)
    }

    /// What the policy of a run made of a profile would let, before one is made. Nothing is
    /// made, and no place on the disk is named: the profiles are the program's own.
    pub(super) fn rules_of_profile(
        app: tauri::AppHandle,
        profile: String,
        files: Option<u32>,
        remember: Option<u32>,
        ask_out: bool,
    ) -> Result<Rules, Failed> {
        let pscript = place_of(&app, "pscript")
            .ok_or_else(|| Failed::new("rules", "the program pscript was not found"))?;
        let shell = app.state::<Shell>();
        let _one = shell.asking_rules.lock().map_err(|_| spoilt("rules"))?;
        core_rules::of_profile(&pscript, &profile, files, remember, ask_out)
    }

    /// What a run made here holds for a person. The program that makes runs lists it; with
    /// that program not found nothing can be listed, and that is said.
    pub(super) fn held_listed(
        app: tauri::AppHandle,
        directory: String,
    ) -> Result<core_held::Listed, Failed> {
        let places = run_of(&app, &directory)?;
        if places.held.is_none() {
            return Ok(core_held::Listed::default());
        }
        let pscript = place_of(&app, "pscript")
            .ok_or_else(|| Failed::new("held", "the program pscript was not found"))?;
        // One listing at a time, whichever run it is of: a page that asks again before it is
        // answered is told so, and no second program is run.
        let shell = app.state::<Shell>();
        let _one = match shell.asking_held.try_lock() {
            Ok(one) => one,
            Err(std::sync::TryLockError::WouldBlock) => {
                return Err(Failed::new("held", "what is held is being listed already"))
            }
            Err(std::sync::TryLockError::Poisoned(_)) => return Err(spoilt("held")),
        };
        core_held::listed(&pscript, &places)
    }

    /// Answer one thing a run holds, under the window's name. Only a run that goes on, or
    /// one whose `running` file is there, is answered: a run that has ended takes no answer.
    /// What is let through is a message or a file the window was shown whole
    /// (`core_held::may_approve`).
    pub(super) fn held_answer(
        app: tauri::AppHandle,
        directory: String,
        name: String,
        how: Answer,
    ) -> Result<(), Failed> {
        let places = going_places(&app, &directory, "held")?;
        let pscript = place_of(&app, "pscript")
            .ok_or_else(|| Failed::new("held", "the program pscript was not found"))?;
        let shell = app.state::<Shell>();
        let _one = shell.asking_held.lock().map_err(|_| spoilt("held"))?;
        core_held::answer(&pscript, &places, &name, how)
    }

    pub(super) fn list_files(app: tauri::AppHandle, directory: String) -> Result<Files, Failed> {
        let places = run_of(&app, &directory)?;
        let list = |dir: &Option<PathBuf>| {
            dir.as_deref()
                .map(core_files::list)
                .transpose()
                .map(Option::unwrap_or_default)
        };
        Ok(Files {
            into: list(&places.files_in)?,
            out: list(&places.files_out)?,
        })
    }

    pub(super) fn put(places: &Places, paths: &[PathBuf]) -> Result<Vec<String>, Failed> {
        let Some(files_in) = &places.files_in else {
            return Err(Failed::new("put", "this run takes no files"));
        };
        // Each is tried: one that cannot be put in does not keep the others out.
        let mut put = Vec::new();
        let mut not = Vec::new();
        for path in paths {
            match core_files::put_in(files_in, path) {
                Ok(name) => put.push(name),
                Err(failed) => not.push(failed.why),
            }
        }
        if not.is_empty() {
            Ok(put)
        } else {
            Err(Failed::new(
                "put",
                format!(
                    "{} put in, {} not: {}",
                    put.len(),
                    not.len(),
                    not.join("; ")
                ),
            ))
        }
    }

    pub(super) fn add_files(
        app: tauri::AppHandle,
        directory: String,
    ) -> Result<Vec<String>, Failed> {
        let places = run_of(&app, &directory)?;
        let Some(chosen) = asking(&app, "choose files to give to the run").blocking_pick_files()
        else {
            return Ok(Vec::new());
        };
        let paths: Vec<PathBuf> = chosen
            .into_iter()
            .filter_map(|file| file.into_path().ok())
            .collect();
        put(&places, &paths)
    }

    /// Put what was last dropped on the window into a run. Which files those are is what the
    /// system said when they were dropped, kept here: the page says only into which run.
    pub(super) fn put_dropped(
        app: tauri::AppHandle,
        directory: String,
    ) -> Result<Vec<String>, Failed> {
        let places = run_of(&app, &directory)?;
        // What was dropped is taken once, and only soon after: not kept for a later asking.
        let dropped = {
            let shell = app.state::<Shell>();
            let mut dropped = shell.dropped.lock().map_err(|_| spoilt("put"))?;
            dropped.take()
        };
        let paths = match dropped {
            Some((when, paths)) if when.elapsed() < Duration::from_secs(15) => paths,
            _ => {
                return Err(Failed::new(
                    "put",
                    "nothing was dropped on the window just now",
                ))
            }
        };
        put(&places, &paths)
    }

    /// Put what the person wrote into a run, as a text file. The page gives the words and
    /// nothing of where they go: the file is named here, in the run's own place for files.
    pub(super) fn put_note(
        app: tauri::AppHandle,
        directory: String,
        text: String,
    ) -> Result<String, Failed> {
        let places = run_of(&app, &directory)?;
        let Some(files_in) = &places.files_in else {
            return Err(Failed::new("put", "this run takes no files"));
        };
        let when = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| u64::try_from(since.as_millis()).unwrap_or(u64::MAX))
            .unwrap_or(0);
        // No more often than a person writes: a page that went wrong does not fill a run.
        {
            let shell = app.state::<Shell>();
            let mut notes = shell.notes.lock().map_err(|_| spoilt("put"))?;
            notes.retain(|at| at.elapsed() < Duration::from_secs(60));
            if notes.len() >= NOTES_A_MINUTE {
                return Err(Failed::new(
                    "put",
                    "that is more than is written in a minute: wait a little",
                ));
            }
            notes.push(Instant::now());
        }
        core_files::put_text(files_in, &text, when)
    }

    pub(super) fn read_out(
        app: tauri::AppHandle,
        directory: String,
        name: String,
    ) -> Result<Text, Failed> {
        let places = run_of(&app, &directory)?;
        let Some(files_out) = &places.files_out else {
            return Err(Failed::new("files", "this run writes no files out"));
        };
        core_files::read_text(files_out, &name)
    }

    pub(super) fn reveal(
        app: tauri::AppHandle,
        directory: String,
        which: String,
    ) -> Result<(), Failed> {
        let places = run_of(&app, &directory)?;
        let shown = match which.as_str() {
            "in" => places.files_in.clone(),
            "out" => places.files_out.clone(),
            _ => Some(places.directory.clone()),
        };
        core_files::reveal(&shown.unwrap_or(places.directory))
    }

    pub(super) fn verify(app: tauri::AppHandle, directory: String) -> Result<String, Failed> {
        let places = run_of(&app, &directory)?;
        core_run::verify(
            &program(&app, "pscript-run")?,
            &places.journal,
            places.key.as_deref(),
        )
    }

    pub(super) fn runs_going(app: &tauri::AppHandle) -> Vec<PathBuf> {
        app.state::<Shell>()
            .going
            .lock()
            .map(|going| going.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Ask every run that is going on to end in order, and wait for them a while.
    pub(super) fn end_all(app: &tauri::AppHandle) {
        for run in runs_going(app) {
            if let Ok(places) = control::places(&run) {
                let _ = control::ask_to_end(&places);
            }
        }
        let until = Instant::now() + Duration::from_secs(20);
        while Instant::now() < until && !runs_going(app).is_empty() {
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// The person was asked, and said to close with runs going on or a model being fetched: the
    /// runs are asked to end and waited for, and the window closes. The fetch is stopped as
    /// the window goes, as it is however the window comes to close.
    pub(super) fn close_anyway(app: tauri::AppHandle) {
        end_all(&app);
        // The runs have been asked and waited for: they are not asked again as the window goes.
        if let Ok(mut closing) = app.state::<Shell>().closing.lock() {
            *closing = true;
        }
        app.exit(0);
    }
}
use now::{end_all, fetch_going, keep_open, runs_going, stop_fetch};

/// Do something that waits, apart from the threads that answer the page, so that the page is
/// answered meanwhile: a dialog left open does not keep a run from being stopped.
async fn aside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, Failed> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|_| spoilt("window"))
}

#[tauri::command]
async fn find_tools(app: tauri::AppHandle) -> Result<Tools, Failed> {
    aside(move || now::find_tools(app)).await
}

#[tauri::command]
async fn choose_program(app: tauri::AppHandle, which: String) -> Result<Option<Tools>, Failed> {
    aside(move || now::choose_program(app, which)).await?
}

#[tauri::command]
async fn reset_tools(app: tauri::AppHandle) -> Result<Tools, Failed> {
    aside(move || now::reset_tools(app)).await?
}

#[tauri::command]
async fn profiles(app: tauri::AppHandle) -> Result<Vec<Profile>, Failed> {
    aside(move || now::profiles(app)).await?
}

#[tauri::command]
async fn suggest_place(app: tauri::AppHandle, profile: String) -> Result<String, Failed> {
    aside(move || now::suggest_place(app, profile)).await?
}

#[tauri::command]
async fn choose_directory(app: tauri::AppHandle) -> Result<Option<String>, Failed> {
    aside(move || now::choose_directory(app)).await
}

#[tauri::command]
async fn list_models(app: tauri::AppHandle) -> Result<Catalog, Failed> {
    aside(move || now::list_models(app)).await?
}

#[tauri::command]
async fn fetch_state(app: tauri::AppHandle) -> Result<FetchState, Failed> {
    aside(move || now::fetch_state(app)).await?
}

#[tauri::command]
async fn fetch_model(app: tauri::AppHandle, url: String, sha256: String) -> Result<(), Failed> {
    aside(move || now::fetch_model(app, url, sha256)).await?
}

#[tauri::command]
async fn stop_fetching(app: tauri::AppHandle) -> Result<(), Failed> {
    aside(move || stop_fetch(&app)).await
}

#[tauri::command]
async fn add_models(app: tauri::AppHandle) -> Result<Added, Failed> {
    aside(move || now::add_models(app)).await?
}

#[tauri::command]
async fn forget_model(app: tauri::AppHandle, path: String) -> Result<Catalog, Failed> {
    aside(move || now::forget_model(app, path)).await?
}

#[tauri::command]
async fn make_run(app: tauri::AppHandle, wanted: Wanted) -> Result<String, Failed> {
    aside(move || now::make_run(app, wanted)).await?
}

#[tauri::command]
async fn open_run(app: tauri::AppHandle, directory: String) -> Result<Opened, Failed> {
    aside(move || now::open_run(app, directory)).await?
}

#[tauri::command]
async fn begin(app: tauri::AppHandle, directory: String) -> Result<(), Failed> {
    aside(move || now::begin(app, directory)).await?
}

#[tauri::command]
async fn ask_to_end(app: tauri::AppHandle, directory: String) -> Result<(), Failed> {
    aside(move || now::ask_to_end(app, directory)).await?
}

#[tauri::command]
async fn full_stop(app: tauri::AppHandle, directory: String) -> Result<(), Failed> {
    aside(move || now::full_stop(app, directory)).await?
}

#[tauri::command]
async fn set_going(app: tauri::AppHandle, directory: String) -> Result<bool, Failed> {
    aside(move || now::set_going(app, directory)).await?
}

#[tauri::command]
async fn rules_of(app: tauri::AppHandle, directory: String) -> Result<Rules, Failed> {
    aside(move || now::rules_of(app, directory)).await?
}

#[tauri::command]
async fn rules_of_profile(
    app: tauri::AppHandle,
    profile: String,
    files: Option<u32>,
    remember: Option<u32>,
    ask_out: bool,
) -> Result<Rules, Failed> {
    aside(move || now::rules_of_profile(app, profile, files, remember, ask_out)).await?
}

#[tauri::command]
async fn held_listed(
    app: tauri::AppHandle,
    directory: String,
) -> Result<core_held::Listed, Failed> {
    aside(move || now::held_listed(app, directory)).await?
}

#[tauri::command]
async fn held_answer(
    app: tauri::AppHandle,
    directory: String,
    name: String,
    how: Answer,
) -> Result<(), Failed> {
    aside(move || now::held_answer(app, directory, name, how)).await?
}

#[tauri::command]
async fn list_files(app: tauri::AppHandle, directory: String) -> Result<Files, Failed> {
    aside(move || now::list_files(app, directory)).await?
}

#[tauri::command]
async fn add_files(app: tauri::AppHandle, directory: String) -> Result<Vec<String>, Failed> {
    aside(move || now::add_files(app, directory)).await?
}

#[tauri::command]
async fn put_dropped(app: tauri::AppHandle, directory: String) -> Result<Vec<String>, Failed> {
    aside(move || now::put_dropped(app, directory)).await?
}

#[tauri::command]
async fn put_note(
    app: tauri::AppHandle,
    directory: String,
    text: String,
) -> Result<String, Failed> {
    aside(move || now::put_note(app, directory, text)).await?
}

#[tauri::command]
async fn read_out(app: tauri::AppHandle, directory: String, name: String) -> Result<Text, Failed> {
    aside(move || now::read_out(app, directory, name)).await?
}

#[tauri::command]
async fn reveal(app: tauri::AppHandle, directory: String, which: String) -> Result<(), Failed> {
    aside(move || now::reveal(app, directory, which)).await?
}

#[tauri::command]
async fn verify(app: tauri::AppHandle, directory: String) -> Result<String, Failed> {
    aside(move || now::verify(app, directory)).await?
}

#[tauri::command]
async fn keep_open_asked(app: tauri::AppHandle) -> Result<(), Failed> {
    aside(move || keep_open(&app)).await
}

#[tauri::command]
async fn close_anyway(app: tauri::AppHandle) -> Result<(), Failed> {
    aside(move || now::close_anyway(app)).await
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Shell::default())
        .setup(|app| {
            let said: Said = read_kept(app.handle(), "programs.json");
            if let Ok(mut now) = app.state::<Shell>().said.lock() {
                *now = said;
            }
            let models: Vec<Model> = read_kept(app.handle(), "models.json");
            if let Ok(mut now) = app.state::<Shell>().models.lock() {
                *now = models;
            }
            let runs: Vec<PathBuf> = read_kept(app.handle(), "runs.json");
            if let Ok(mut made) = app.state::<Shell>().made.lock() {
                made.extend(runs);
            }
            Ok(())
        })
        // What is dropped on the window is kept here as the system said it, for a moment; what
        // was dropped before is forgotten when something new is held over the window.
        .on_webview_event(|webview, event| {
            let now = match event {
                WebviewEvent::DragDrop(DragDropEvent::Drop { paths, .. }) => {
                    Some((Instant::now(), paths.clone()))
                }
                _ => None,
            };
            if let Ok(mut dropped) = webview.app_handle().state::<Shell>().dropped.lock() {
                *dropped = now;
            }
        })
        // A window with runs going on, or with a model being fetched, does not close without a
        // word: the page asks first, and says which. Asked to close again soon after, with the
        // question not answered, it closes: a page that does not answer cannot hold it open.
        // An answer to keep it open is an answer, and the next asking is asked anew.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let shell = app.state::<Shell>();
                let closing = shell.closing.lock().map(|closing| *closing).unwrap_or(true);
                let Ok(mut asked) = shell.close_asked.lock() else {
                    return;
                };
                let again = asked.is_some_and(|when| when.elapsed() < Duration::from_secs(60));
                let why = CloseAsked {
                    runs: runs_going(app).len(),
                    fetching: fetch_going(app),
                };
                if !closing && !again && (why.runs > 0 || why.fetching) {
                    *asked = Some(Instant::now());
                    api.prevent_close();
                    let _ = app.emit("close-asked", why);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            find_tools,
            choose_program,
            reset_tools,
            profiles,
            suggest_place,
            choose_directory,
            list_models,
            add_models,
            fetch_state,
            fetch_model,
            stop_fetching,
            forget_model,
            make_run,
            open_run,
            begin,
            ask_to_end,
            full_stop,
            set_going,
            rules_of,
            rules_of_profile,
            held_listed,
            held_answer,
            list_files,
            add_files,
            put_dropped,
            put_note,
            read_out,
            reveal,
            verify,
            keep_open_asked,
            close_anyway
        ])
        .build(tauri::generate_context!())
        .expect("the window could not be opened")
        .run(|app, event| {
            // However the window comes to close: a run is not left to a window that is gone.
            if let RunEvent::Exit = event {
                // A fetch is not left to a window that is gone either.
                stop_fetch(app);
                let asked = app
                    .state::<Shell>()
                    .closing
                    .lock()
                    .map(|closing| *closing)
                    .unwrap_or(false);
                if !asked {
                    end_all(app);
                }
            }
        });
}
