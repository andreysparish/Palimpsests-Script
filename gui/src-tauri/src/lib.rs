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
//!   read from the file itself (`add_models`);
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
use pscript_gui_core::files::{self as core_files, Listed, Text};
use pscript_gui_core::make::{self as core_make, Profile, Wanted};
use pscript_gui_core::models::{self as core_models, Model};
use pscript_gui_core::run::{self as core_run, Told};
use pscript_gui_core::tools::{self as core_tools, Tools};
use pscript_gui_core::Failed;
use serde::{Deserialize, Serialize};
use tauri::{DragDropEvent, Emitter, Manager, RunEvent, WebviewEvent, WindowEvent};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder};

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
    /// The runs this shell made, on this day or an earlier one: kept in `runs.json`.
    made: Mutex<HashSet<PathBuf>>,
    /// The runs that are going on.
    going: Mutex<HashSet<PathBuf>>,
    /// When words written on the page were last put into a run: no more than so many a minute.
    notes: Mutex<Vec<Instant>>,
    /// What was last dropped on the window, as the system said it, and when.
    dropped: Mutex<Option<(Instant, Vec<PathBuf>)>>,
    /// Whether the window is closing because the person said to, with runs going on.
    closing: Mutex<bool>,
    /// When the person was last asked whether to close with runs going on.
    close_asked: Mutex<Option<Instant>>,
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
    models: Vec<Model>,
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

fn write_kept<T: Serialize>(app: &tauri::AppHandle, name: &str, what: &T) {
    let Some(file) = kept(app, name) else { return };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string(what) {
        let _ = std::fs::write(file, text);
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

/// Where one of the two programs is: where it was said to be, beside this program, along `PATH`.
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
    pub(super) fn list_models(app: tauri::AppHandle) -> Result<Vec<Model>, Failed> {
        let shell = app.state::<Shell>();
        // The files are looked at with the catalog let go of: one that is slow to read does
        // not keep everything else that needs the catalog waiting.
        let was = shell
            .models
            .lock()
            .map(|models| models.clone())
            .map_err(|_| spoilt("models"))?;
        let now = core_models::refreshed(&was);
        {
            let mut models = shell.models.lock().map_err(|_| spoilt("models"))?;
            // What was added meanwhile is kept.
            let added: Vec<Model> = models
                .iter()
                .filter(|model| !was.iter().any(|one| one.path == model.path))
                .cloned()
                .collect();
            *models = added.into_iter().fold(now, core_models::with);
        }
        let now = shell
            .models
            .lock()
            .map(|models| models.clone())
            .map_err(|_| spoilt("models"))?;
        write_kept(&app, "models.json", &now);
        Ok(now)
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
            models.clone()
        };
        write_kept(&app, "models.json", &now);
        Ok(Added {
            models: now,
            refused,
        })
    }

    /// Take a model out of the catalog. Its file is not touched.
    pub(super) fn forget_model(app: tauri::AppHandle, path: String) -> Result<Vec<Model>, Failed> {
        let now = {
            let shell = app.state::<Shell>();
            let mut models = shell.models.lock().map_err(|_| spoilt("models"))?;
            *models = core_models::without(std::mem::take(&mut *models), Path::new(&path));
            models.clone()
        };
        write_kept(&app, "models.json", &now);
        Ok(now)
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
        let made = core_make::make(
            &program(&app, "pscript")?,
            &program(&app, "pscript-run")?,
            &wanted,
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

    /// The person was asked, and said to close with runs going on: they are asked to end, waited
    /// for, and the window closes.
    pub(super) fn close_anyway(app: tauri::AppHandle) {
        end_all(&app);
        // The runs have been asked and waited for: they are not asked again as the window goes.
        if let Ok(mut closing) = app.state::<Shell>().closing.lock() {
            *closing = true;
        }
        app.exit(0);
    }
}
use now::{end_all, runs_going};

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
async fn list_models(app: tauri::AppHandle) -> Result<Vec<Model>, Failed> {
    aside(move || now::list_models(app)).await?
}

#[tauri::command]
async fn add_models(app: tauri::AppHandle) -> Result<Added, Failed> {
    aside(move || now::add_models(app)).await?
}

#[tauri::command]
async fn forget_model(app: tauri::AppHandle, path: String) -> Result<Vec<Model>, Failed> {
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
        // A window with runs going on does not close without a word: the page asks first. Asked
        // to close again soon after, it closes: a page that does not answer cannot hold it open.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let shell = app.state::<Shell>();
                let closing = shell.closing.lock().map(|closing| *closing).unwrap_or(true);
                let Ok(mut asked) = shell.close_asked.lock() else {
                    return;
                };
                let again = asked.is_some_and(|when| when.elapsed() < Duration::from_secs(60));
                if !closing && !again && !runs_going(app).is_empty() {
                    *asked = Some(Instant::now());
                    api.prevent_close();
                    let _ = app.emit("close-asked", ());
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
            forget_model,
            make_run,
            open_run,
            begin,
            ask_to_end,
            full_stop,
            set_going,
            list_files,
            add_files,
            put_dropped,
            put_note,
            read_out,
            reveal,
            verify,
            close_anyway
        ])
        .build(tauri::generate_context!())
        .expect("the window could not be opened")
        .run(|app, event| {
            // However the window comes to close: a run is not left to a window that is gone.
            if let RunEvent::Exit = event {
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
