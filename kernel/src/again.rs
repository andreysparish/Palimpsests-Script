//! Set going again by an operator: the `resume` file.
//!
//! A rule of the policy can pause an actor, set it to holding or switch it
//! to its fallback: a budget that was overrun does, and so does a signal or
//! another actor's request that a rule heeds. Such an actor is told so at
//! every call and waits. It is an operator's to say that it may go on, and
//! this is how a person says so to a run that is going: a file named
//! `resume` in the watchdog's directory, beside `end` and `stop`.
//!
//! The file holds who asks: a name of 1 to 64 of the letters a to z and A
//! to Z, digits and `. _ - @`, on its first line, as an answer to what is
//! held does. A file that holds no such name, or one of the names the run
//! itself acts under (`end-file`, `stop-file`), is heeded all the same, as
//! `end` is, under the name `resume-file`. It is heeded once it has been
//! seen unchanged for a moment, so that a name still being written is not
//! missed; one that cannot be read is tried again for a while before it is
//! heeded without its name.
//!
//! Every actor that is paused, holding or switched is then running again,
//! whatever set it so, with all that was counted against it begun afresh,
//! and each is recorded with the name. An actor that was stopped or killed
//! stays so, the fallback and the operators' actors are not reached, and
//! nothing is undone of a full stop. A file that finds nothing paused
//! leaves no record. The file is removed when it has been heeded, and one
//! left from before is removed when a run begins; a run that is being
//! stopped or asked to end heeds none.
//!
//! A name in a file is a word, not proof of who wrote it. An actor that
//! is not confined can make the file, and so set itself going again: a run
//! whose actors are not confined says so as it begins.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// The file in the watchdog's directory that sets paused actors going again.
pub const RESUME_FILE: &str = "resume";
/// Under what name it is heeded when it holds none.
pub const BY_FILE: &str = "resume-file";
/// Names the run itself acts under: a file that holds one is heeded as one that holds none.
const OWN: [&str; 3] = ["end-file", "stop-file", BY_FILE];
/// How long the file is seen unchanged before it is heeded.
pub const SETTLED: Duration = Duration::from_millis(300);
/// How long a file that cannot be read is tried again before it is heeded without its name.
pub const TRIED: Duration = Duration::from_secs(2);
/// No more of the file is read than this.
const READ_AT_MOST: u64 = 1024;

/// A file as it was seen: its length and when it was written.
type Seen = (u64, Option<SystemTime>);

/// The `resume` file of a run, looked at as the run goes.
pub struct Resume {
    file: PathBuf,
    /// The file as last seen, and since when it has been so.
    seen: Option<(Seen, Instant)>,
    /// It was to be removed and could not be: not heeded while it is as it was.
    left: Option<Seen>,
    /// What is to be said of it.
    said: Vec<String>,
}

impl Resume {
    pub fn new(dir: &Path) -> Self {
        Resume {
            file: dir.join(RESUME_FILE),
            seen: None,
            left: None,
            said: Vec::new(),
        }
    }

    pub fn file(&self) -> &Path {
        &self.file
    }

    /// What there is to say of the file since this was last asked.
    pub fn take_said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }

    fn as_it_is(&self) -> Option<(fs::Metadata, Seen)> {
        // The file itself, not what a link by its name leads to.
        let about = fs::symlink_metadata(&self.file).ok()?;
        let seen = (about.len(), about.modified().ok());
        Some((about, seen))
    }

    /// Remove the file, whatever it is. One that cannot be removed is not heeded as it is,
    /// and that is said.
    fn remove(&mut self, why: &str) {
        self.seen = None;
        let Err(error) = fs::remove_file(&self.file).or_else(|_| fs::remove_dir(&self.file)) else {
            return;
        };
        self.left = self.as_it_is().map(|(_, seen)| seen);
        if self.left.is_some() {
            self.said.push(format!(
                "{} {why} and could not be removed ({error}): it is not heeded as it is",
                self.file.display()
            ));
        }
    }

    /// Remove one left from before: a wish made of an earlier run is not one of this.
    pub fn clear(&mut self) {
        if self.as_it_is().is_some() {
            self.remove("was left from before");
        }
    }

    /// The file was heeded: it is removed.
    pub fn heeded(&mut self) {
        self.remove("was heeded");
    }

    /// Who asks for what is paused to go on, once the file has been there unchanged for a
    /// moment. `None` while it is not there, or not yet to be heeded.
    pub fn asked(&mut self) -> Option<String> {
        self.asked_at(Instant::now())
    }

    /// As `asked`, at a moment that is named.
    pub fn asked_at(&mut self, now: Instant) -> Option<String> {
        let Some((about, is)) = self.as_it_is() else {
            self.seen = None;
            self.left = None;
            return None;
        };
        if self.left == Some(is) {
            // It may be removable by now; nothing more is said of it if not.
            if fs::remove_file(&self.file)
                .or_else(|_| fs::remove_dir(&self.file))
                .is_ok()
            {
                self.left = None;
            }
            return None;
        }
        let since = match self.seen {
            Some((was, since)) if was == is => since,
            _ => {
                self.seen = Some((is, now));
                return None;
            }
        };
        let settled = now.saturating_duration_since(since);
        if settled < SETTLED {
            return None;
        }
        // What is not a file holds no name: it is heeded as the file is that holds none.
        if !about.is_file() {
            return Some(BY_FILE.to_string());
        }
        let mut bytes = Vec::new();
        let read = fs::File::open(&self.file)
            .and_then(|from| from.take(READ_AT_MOST).read_to_end(&mut bytes));
        if let Err(error) = read {
            // Held by whoever writes it, perhaps: tried again, and not for ever.
            if settled < SETTLED + TRIED {
                return None;
            }
            self.said.push(format!(
                "{} could not be read ({error}): it is heeded as {BY_FILE}",
                self.file.display()
            ));
            return Some(BY_FILE.to_string());
        }
        // Changed while it was read: the moment begins again.
        if self.as_it_is().map(|(_, seen)| seen) != Some(is) {
            self.seen = None;
            return None;
        }
        // The first line is the name, whatever follows it.
        // (In UTF-16 the cut falls between two letters, as it does in UTF-8.)
        if let Some(end) = bytes.iter().position(|&byte| byte == b'\n') {
            bytes.truncate(end);
        }
        let name = crate::held::name_in(&bytes).filter(|name| !OWN.contains(&name.as_str()));
        Some(name.unwrap_or_else(|| BY_FILE.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(test: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("pscript-again-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    /// The moments of a test are named, not waited for.
    struct Clock(Instant);

    impl Clock {
        fn after(&mut self, ms: u64) -> Instant {
            self.0 += Duration::from_millis(ms);
            self.0
        }
    }

    /// Seen, and seen again a moment later: heeded, if it is to be.
    fn heeded(resume: &mut Resume, clock: &mut Clock) -> Option<String> {
        assert_eq!(
            resume.asked_at(clock.after(1)),
            None,
            "not at the first sight of it"
        );
        resume.asked_at(clock.after(300))
    }

    #[test]
    fn the_file_is_heeded_a_moment_after_it_was_written_under_the_name_it_holds() {
        let dir = dir("name");
        let mut resume = Resume::new(&dir);
        let mut clock = Clock(Instant::now());
        assert_eq!(resume.asked_at(clock.after(0)), None, "nothing is there");
        assert_eq!(resume.asked(), None);
        fs::write(resume.file(), "anna\nand more that is not read as a name\n").unwrap();
        // Not at the first sight of it, nor before a moment has gone by.
        assert_eq!(resume.asked_at(clock.after(1)), None);
        assert_eq!(resume.asked_at(clock.after(299)), None);
        assert_eq!(resume.asked_at(clock.after(1)).as_deref(), Some("anna"));
        resume.heeded();
        assert!(!resume.file().exists() && resume.take_said().is_empty());
        assert_eq!(resume.asked_at(clock.after(1000)), None);
        // One that holds no name, or what is not one, or a name the run acts under itself,
        // is heeded as the file's own.
        let long = "x".repeat(65);
        for held in [
            "",
            "\n",
            "two words",
            &long,
            "імʼя",
            "end-file",
            "stop-file",
            "resume-file",
        ] {
            fs::write(resume.file(), held).unwrap();
            assert_eq!(
                heeded(&mut resume, &mut clock).as_deref(),
                Some(BY_FILE),
                "{held:?}"
            );
            resume.heeded();
        }
        // What follows the first line is not held against the name, whatever it is.
        let mut odd = b"anna\n".to_vec();
        odd.extend([0xff, 0xfe, 0x00, 0xc3]);
        odd.extend(vec![b'x'; 4000]);
        fs::write(resume.file(), odd).unwrap();
        assert_eq!(heeded(&mut resume, &mut clock).as_deref(), Some("anna"));
        resume.heeded();
        // As Windows writes text.
        let wide: Vec<u8> = [0xff, 0xfe]
            .into_iter()
            .chain("oleh\r\n".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        fs::write(resume.file(), wide).unwrap();
        assert_eq!(heeded(&mut resume, &mut clock).as_deref(), Some("oleh"));
        resume.heeded();
        assert!(resume.take_said().is_empty());
    }

    #[test]
    fn a_file_that_is_still_being_written_is_waited_for() {
        let dir = dir("slow");
        let mut resume = Resume::new(&dir);
        let mut clock = Clock(Instant::now());
        fs::write(resume.file(), "").unwrap();
        assert_eq!(resume.asked_at(clock.after(1)), None);
        assert_eq!(resume.asked_at(clock.after(200)), None, "not yet a moment");
        // Changed before the moment was over: the moment begins again.
        fs::write(resume.file(), "anna\n").unwrap();
        assert_eq!(resume.asked_at(clock.after(1)), None);
        assert_eq!(
            resume.asked_at(clock.after(200)),
            None,
            "a moment after the change, not after the first sight"
        );
        assert_eq!(resume.asked_at(clock.after(100)).as_deref(), Some("anna"));
    }

    #[test]
    fn what_is_not_a_file_is_heeded_as_one_that_holds_no_name_and_one_left_is_cleared() {
        let dir = dir("odd");
        let mut resume = Resume::new(&dir);
        let mut clock = Clock(Instant::now());
        fs::create_dir(resume.file()).unwrap();
        assert_eq!(heeded(&mut resume, &mut clock).as_deref(), Some(BY_FILE));
        resume.heeded();
        assert!(!resume.file().exists());
        // A link is not followed to a name.
        #[cfg(unix)]
        {
            let named = dir.join("named");
            fs::write(&named, "anna\n").unwrap();
            std::os::unix::fs::symlink(&named, resume.file()).unwrap();
            assert_eq!(heeded(&mut resume, &mut clock).as_deref(), Some(BY_FILE));
            resume.heeded();
            assert!(named.exists() && fs::symlink_metadata(resume.file()).is_err());
        }
        assert!(resume.take_said().is_empty());
        // One that cannot be removed is said once, and is not heeded again as it is.
        fs::create_dir(resume.file()).unwrap();
        fs::write(resume.file().join("inside"), "").unwrap();
        assert_eq!(heeded(&mut resume, &mut clock).as_deref(), Some(BY_FILE));
        resume.heeded();
        let said = resume.take_said();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].contains("was heeded and could not be removed"),
            "{said:?}"
        );
        for _ in 0..5 {
            assert_eq!(resume.asked_at(clock.after(400)), None);
        }
        assert!(resume.take_said().is_empty());
        // Changed, it is another wish: heeded as any, and removed now that it can be.
        // A directory's time is as coarse as the system's clock, and all of this can be
        // done within one tick of it: changed until it shows.
        let time = |resume: &Resume| {
            fs::symlink_metadata(resume.file())
                .unwrap()
                .modified()
                .unwrap()
        };
        let before = time(&resume);
        fs::remove_file(resume.file().join("inside")).unwrap();
        for _ in 0..500 {
            if time(&resume) != before {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
            fs::write(resume.file().join("inside"), "").unwrap();
            fs::remove_file(resume.file().join("inside")).unwrap();
        }
        assert_ne!(time(&resume), before, "the directory's time never changed");
        assert_eq!(heeded(&mut resume, &mut clock).as_deref(), Some(BY_FILE));
        resume.heeded();
        assert!(!resume.file().exists() && resume.take_said().is_empty());
        fs::write(resume.file(), "anna").unwrap();
        assert_eq!(heeded(&mut resume, &mut clock).as_deref(), Some("anna"));
        // A run that begins removes what was left from before, and says so of what it cannot.
        let mut next = Resume::new(&dir);
        next.clear();
        assert!(!resume.file().exists() && next.take_said().is_empty());
        next.clear();
        assert!(
            next.take_said().is_empty(),
            "nothing there is nothing to say"
        );
        fs::create_dir(next.file()).unwrap();
        fs::write(next.file().join("inside"), "").unwrap();
        next.clear();
        let said = next.take_said();
        assert!(
            said.len() == 1 && said[0].contains("was left from before"),
            "{said:?}"
        );
        for _ in 0..3 {
            assert_eq!(
                next.asked_at(clock.after(400)),
                None,
                "and it is not heeded in this run"
            );
        }
    }

    /// A file that could not be removed is removed when it can be, without being heeded again.
    #[cfg(unix)]
    #[test]
    fn a_file_that_could_not_be_removed_is_removed_when_it_can_be() {
        use std::os::unix::fs::PermissionsExt;
        let dir = dir("kept");
        let mut resume = Resume::new(&dir);
        let mut clock = Clock(Instant::now());
        fs::write(resume.file(), "anna\n").unwrap();
        let closed = |mode| fs::set_permissions(&dir, fs::Permissions::from_mode(mode)).unwrap();
        closed(0o555);
        if fs::write(dir.join("probe"), "").is_ok() {
            // Whoever runs this writes everywhere: there is nothing to try.
            return;
        }
        assert_eq!(heeded(&mut resume, &mut clock).as_deref(), Some("anna"));
        resume.heeded();
        assert_eq!(resume.take_said().len(), 1);
        assert_eq!(resume.asked_at(clock.after(400)), None);
        assert!(resume.file().exists());
        closed(0o755);
        assert_eq!(resume.asked_at(clock.after(400)), None);
        assert!(!resume.file().exists() && resume.take_said().is_empty());
    }

    /// A file that cannot be read is tried again for a while, and then heeded without its name.
    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_read_is_tried_again_and_then_heeded_without_its_name() {
        use std::os::unix::fs::PermissionsExt;
        let dir = dir("unread");
        let mut resume = Resume::new(&dir);
        let mut clock = Clock(Instant::now());
        fs::write(resume.file(), "anna\n").unwrap();
        fs::set_permissions(resume.file(), fs::Permissions::from_mode(0o000)).unwrap();
        if fs::File::open(resume.file()).is_ok() {
            // Whoever runs this reads everything: there is nothing to try.
            return;
        }
        assert_eq!(resume.asked_at(clock.after(1)), None);
        assert_eq!(resume.asked_at(clock.after(300)), None);
        assert_eq!(resume.asked_at(clock.after(1999)), None);
        assert!(resume.take_said().is_empty());
        assert_eq!(resume.asked_at(clock.after(2)).as_deref(), Some(BY_FILE));
        let said = resume.take_said();
        assert!(
            said.len() == 1 && said[0].contains("could not be read"),
            "{said:?}"
        );
    }
}
