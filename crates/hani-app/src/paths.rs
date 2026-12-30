// SPDX-License-Identifier: AGPL-3.0-only

//! Where the application keeps its own files.
//!
//! Three kinds of file, in three places, and the operating system is asked
//! where each belongs through the `dir_spec` crate:
//!
//! | | What | Linux | macOS | Windows |
//! |---|---|---|---|---|
//! | **Settings** | Chosen once and expected to survive a reinstall: the printer, the slicer, the puck's buttons | `~/.config` | `~/Library/Application Support` | `%APPDATA%` |
//! | **Data** | Made by the user and worth sharing: brushes | `~/.local/share` | `~/Library/Application Support` | `%APPDATA%` |
//! | **State** | Recovered from, not set: the autosave, the recent files | `~/.local/state` | `~/Library/Application Support` | `%LOCALAPPDATA%` |
//!
//! each under a directory named for the application. `XDG_CONFIG_HOME`,
//! `XDG_DATA_HOME` and `XDG_STATE_HOME` move them, on every platform, when
//! they are set and absolute. A relative value is ignored: it would resolve
//! against whatever directory the application happened to be started from,
//! which is not the same from one session to the next and is exactly when
//! these files are read.
//!
//! This module did all of that by hand before it asked `dir_spec`, and to
//! the same answers on Linux and Windows. What changed on macOS is that the
//! three variables are honoured there too.
//!
//! # The one thing the crate is not asked
//!
//! Settings and state must be different directories: an autosave sitting
//! beside the settings reads as a document the user chose to keep. On macOS
//! the platform's answer to all three questions is the same directory, so
//! state and data each go in a directory of their own inside it there, and
//! anywhere else an environment makes two of them the same.

// In a browser there are no folders: every directory is `None`, so a
// setting is not kept and a file is not looked for, the same as a machine
// with no home directory. Shadows the crate, which is native only. See
// `docs/WEB.md`.
#[cfg(target_arch = "wasm32")]
mod dir_spec {
    use std::path::PathBuf;
    pub fn config_home() -> Option<PathBuf> {
        None
    }
    pub fn state_home() -> Option<PathBuf> {
        None
    }
    pub fn data_home() -> Option<PathBuf> {
        None
    }
}

use std::path::PathBuf;

/// Everything the application writes lives under a directory of this name.
const APPLICATION: &str = "hanisculpt";

/// Where settings live. See the table at the top of this module.
fn config_directory() -> Option<PathBuf> {
    Some(dir_spec::config_home()?.join(APPLICATION))
}

/// The user's data directory itself (`$XDG_DATA_HOME`, `~/.local/share`),
/// not the application's folder in it: where desktop entries and icons go.
/// See `desktop_entry.rs`.
pub fn xdg_data_home() -> Option<PathBuf> {
    dir_spec::data_home()
}

/// `base`, in the application's directory, and in `apart` inside that when
/// it would otherwise be the settings' own directory.
fn apart_from_config(base: Option<PathBuf>, apart: &str) -> Option<PathBuf> {
    let directory = base?.join(APPLICATION);
    if Some(&directory) == config_directory().as_ref() {
        return Some(directory.join(apart));
    }
    Some(directory)
}

/// Where recoverable state lives.
///
/// **Never the same directory as [`config_directory`].** That invariant is
/// what `the_three_kinds_are_three_places` pins.
fn state_directory() -> Option<PathBuf> {
    apart_from_config(dir_spec::state_home(), "State")
}

/// Where what the user made lives: brushes, today.
fn data_directory() -> Option<PathBuf> {
    apart_from_config(dir_spec::data_home(), "Data")
}

/// A settings file under [`config_directory`].
///
/// For things the user chose and would expect to survive a reinstall.
pub fn config_file(name: &str) -> Option<PathBuf> {
    Places::of_user().config_file(name)
}

/// A file or a directory of the user's own making under
/// [`data_directory`].
///
/// For things worth copying to another machine or handing to someone else:
/// a brush is the first of them.
pub fn data_file(name: &str) -> Option<PathBuf> {
    Places::of_user().data_file(name)
}

/// A state file under [`state_directory`].
///
/// For things the application recovers from rather than things the user set.
/// The autosave lives here and not in the config directory precisely so it is
/// never mistaken for a document.
pub fn state_file(name: &str) -> Option<PathBuf> {
    Places::of_user().state_file(name)
}

/// The three directories as one value, handed to what reads and writes the
/// application's files when it is built, and with them where the slicer and
/// its presets are looked for, which are not the application's own.
///
/// **So that a test's application never looks at the user's.** The
/// constructor the tests build through used to read the real crash report
/// (and delete it), the real autosave (and rename one it could not read)
/// and the real recent list, and only then be pointed at a scratch folder
/// (issue 194). The tests run on threads of one process, so the
/// environment variables above cannot be set for one test and not for the
/// one beside it: the places are a value instead, the user's in
/// [`Places::of_user`] and a scratch folder's in a test.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places {
    config: Option<PathBuf>,
    data: Option<PathBuf>,
    state: Option<PathBuf>,
    slicer: crate::slicer::Roots,
    /// The folder of a test's own that the three are in, if it was made for
    /// them: it goes with the last copy of this ([`Places::of_its_own`]).
    #[cfg(test)]
    own: Option<std::sync::Arc<hani_core::testing::Scratch>>,
}

impl Places {
    /// The user's own: the table at the top of this module.
    #[cfg(not(test))]
    pub fn of_user() -> Self {
        Self::resolved()
    }

    /// In a test build, three folders in [`test_root`] in place of the
    /// user's. A test hands what it builds a folder of its own; this is for
    /// what still asks for the user's by name, through the free functions
    /// above, which a first run of the tests against a scratch copy of the
    /// three directories found writing `update.conf`, `update.state` and
    /// `update.lock` and reading `slicer.conf` and `printer.conf` (issue
    /// 194). A test of how the user's directories are worked out asks
    /// [`Places::resolved`].
    #[cfg(test)]
    pub fn of_user() -> Self {
        Self::under(&test_root().join("user"))
    }

    /// The user's own, worked out from the environment as the table at the
    /// top of this module says.
    fn resolved() -> Self {
        Self {
            config: config_directory(),
            data: data_directory(),
            state: state_directory(),
            slicer: crate::slicer::Roots::of_user(),
            #[cfg(test)]
            own: None,
        }
    }

    /// Three folders inside `root`, for a test, and a machine beside them
    /// with no slicer on it.
    #[cfg(test)]
    pub(crate) fn under(root: &std::path::Path) -> Self {
        Self {
            config: Some(root.join("config")),
            data: Some(root.join("data")),
            state: Some(root.join("state")),
            slicer: crate::slicer::Roots::under(&root.join("machine")),
            own: None,
        }
    }

    /// Three folders in a new one that nothing else is given, which is
    /// removed when the last copy of this is dropped: with the application
    /// built over it, or with the test (issue 599).
    #[cfg(test)]
    pub(crate) fn of_its_own(name: &str) -> Self {
        let own = hani_core::testing::Scratch::under(test_root(), name);
        let places = Self::under(&own);
        Self { own: Some(std::sync::Arc::new(own)), ..places }
    }

    /// What [`Places::of_user`] would be if the environment named `config`,
    /// `data` and `state` as the user's three folders, as `XDG_CONFIG_HOME`
    /// and the others do: a folder named for the application in each. No
    /// slicer is looked for.
    #[cfg(test)]
    pub(crate) fn in_bases(
        config: &std::path::Path,
        data: &std::path::Path,
        state: &std::path::Path,
    ) -> Self {
        Self {
            config: Some(config.join(APPLICATION)),
            data: Some(data.join(APPLICATION)),
            state: Some(state.join(APPLICATION)),
            slicer: crate::slicer::Roots::default(),
            own: None,
        }
    }

    /// A folder of the test's own, for an application built by one: one a
    /// thread, so tests running side by side never share a file, and a test
    /// that builds a second application on its thread finds what the first
    /// one left, as a relaunch would.
    #[cfg(test)]
    pub(crate) fn of_this_test() -> Self {
        Self::under(&test_root().join(format!("{:?}", std::thread::current().id())))
    }

    /// A settings file. See [`config_file`].
    pub fn config_file(&self, name: &str) -> Option<PathBuf> {
        Some(self.config.as_ref()?.join(name))
    }

    /// A file of the user's own making. See [`data_file`].
    pub fn data_file(&self, name: &str) -> Option<PathBuf> {
        Some(self.data.as_ref()?.join(name))
    }

    /// A state file. See [`state_file`].
    pub fn state_file(&self, name: &str) -> Option<PathBuf> {
        Some(self.state.as_ref()?.join(name))
    }

    /// Where a slicer and its presets are looked for. See `slicer.rs`.
    pub(crate) fn slicer_roots(&self) -> &crate::slicer::Roots {
        &self.slicer
    }

    /// These, with a slicer looked for in `slicer`.
    #[cfg(test)]
    pub(crate) fn with_slicer_roots(self, slicer: crate::slicer::Roots) -> Self {
        Self { slicer, ..self }
    }

    /// The three folders there are, for what is asked of each: the sweep of
    /// parts at start-up (`files/replacing.rs`).
    pub fn folders(&self) -> impl Iterator<Item = &std::path::Path> {
        [&self.config, &self.data, &self.state].into_iter().flatten().map(PathBuf::as_path)
    }
}

/// The `key = value` pairs in one of this application's flat config files.
///
/// Blank lines and `#` comments are skipped, a line with no `=` is skipped, and
/// both halves are trimmed. A byte-order mark at the head of the text, which
/// some editors put there, is no part of the first line ([`marked`]). What a
/// key MEANS, and what to do about one that is unknown or unparseable, is the caller's business and differs per file --
/// `printer.rs` falls back to a default port, `spacemouse.rs` leaves the
/// binding alone, `welcome.rs` treats anything but `false` as yes. For what
/// is on the settings store (`settings.rs`) it is one rule, the registry's.
///
/// **Extracted at the third copy and not before.** `printer.rs` and
/// `spacemouse.rs` each grew this loop independently and each documented that
/// it matched the other; `welcome.rs` made three, which is where duplication
/// stops being cheaper than an abstraction. Only the scanning is shared: a
/// "config file" type that also owned the defaults would have to know all three
/// schemas, which is the wrong abstraction rather than a missing one.
pub fn entries(text: &str) -> impl Iterator<Item = (&str, &str)> {
    marked(text).1.lines().filter_map(entry)
}

/// The `key = value` pair of one line of such a file, if it holds one: the
/// one rule of [`entries`] for a line, for whoever writes a file back line
/// by line (`settings.rs`).
pub fn entry(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    Some((key.trim(), value.trim()))
}

/// `text` as the byte-order mark at its head, or nothing, and what follows
/// it. The mark is no part of the first line, and is kept by whoever writes
/// the text back.
pub fn marked(text: &str) -> (&str, &str) {
    const MARK: char = '\u{feff}';
    text.strip_prefix(MARK).map_or(("", text), |rest| text.split_at(text.len() - rest.len()))
}

/// The folder a test binary keeps its files in, in the temporary directory:
/// a [`hani_core::testing::Scratch`] of the process's own, made new and
/// empty the first time it is asked for, so that nothing an earlier run left
/// is handed to this one.
///
/// A static is never dropped, so the folder is removed as the process
/// exits, by `atexit`, after the last test (issue 528). On Windows a run that
/// ends with a failure leaves it: the harness ends the process there with no
/// word to the C library.
#[cfg(test)]
pub(crate) fn test_root() -> &'static std::path::Path {
    static ROOT: std::sync::OnceLock<hani_core::testing::Scratch> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| {
        unsafe extern "C" {
            fn atexit(callback: extern "C" fn()) -> std::ffi::c_int;
        }
        extern "C" fn remove_the_root() {
            if let Some(root) = ROOT.get() {
                root.remove();
            }
        }
        // SAFETY: `atexit` takes a function of no arguments and no
        // result, which `remove_the_root` is; it is called once, at
        // exit, on the thread that exits.
        unsafe { atexit(remove_the_root) };
        hani_core::testing::Scratch::new("test-places")
    })
}

/// An absolute path, spelled the way the platform running the tests spells one.
///
/// **`/thing` is not absolute on Windows.** It has no drive letter, so
/// `is_absolute` is false and every fixture that builds a path that way is
/// quietly testing the rejection branch instead of the one it meant. Ten tests
/// across three modules failed exactly that way the first time this crate was
/// built for Windows.
#[cfg(test)]
pub(crate) fn absolute(rest: &str) -> PathBuf {
    if cfg!(target_os = "windows") {
        PathBuf::from(format!(r"C:\{}", rest.replace('/', r"\")))
    } else {
        PathBuf::from(format!("/{rest}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A byte-order mark at the head of a file is no part of its first
    /// key, whichever reader asks; one anywhere else is what it is, a
    /// letter of the line it is on.
    #[test]
    fn a_mark_at_the_head_of_a_file_is_no_part_of_its_first_key() {
        let read = |text| entries(text).collect::<Vec<_>>();
        assert_eq!(read("\u{feff}format = 1\nport = 7\n"), [("format", "1"), ("port", "7")]);
        assert_eq!(read("\u{feff}# by hand\nport = 7\n"), [("port", "7")]);
        assert_eq!(
            read("format = 1\n\u{feff}port = 7\n"),
            [("format", "1"), ("\u{feff}port", "7")]
        );
        assert_eq!(marked("\u{feff}port = 7\n"), ("\u{feff}", "port = 7\n"));
        assert_eq!(marked("port = 7\n"), ("", "port = 7\n"));
        assert_eq!(marked(""), ("", ""));
    }

    /// The check a hand-rolled copy is most likely to drop, and the one
    /// the crate is trusted with now. A relative value resolves against
    /// the working directory, which is not stable across sessions.
    #[test]
    fn a_relative_environment_value_is_ignored_in_favour_of_home() {
        // Asserted through the predicate rather than by setting the variable,
        // because the environment is process-wide and the test harness runs
        // these in parallel.
        assert!(!PathBuf::from("relative/path").is_absolute());
        assert!(absolute("absolute/path").is_absolute());
        // And of the crate itself, whatever this machine's environment is:
        // what it hands back is never relative.
        for directory in [dir_spec::config_home(), dir_spec::data_home(), dir_spec::state_home()]
            .into_iter()
            .flatten()
        {
            assert!(directory.is_absolute(), "{} is not absolute", directory.display());
        }
    }

    #[test]
    fn every_kind_lands_under_the_application_directory() {
        let user = Places::resolved();
        for built in [user.config_file("thing"), user.data_file("thing"), user.state_file("thing")]
        {
            let Some(path) = built else {
                continue;
            };
            assert!(
                path.to_string_lossy().contains(APPLICATION),
                "{} is not under the application directory",
                path.display()
            );
            assert!(path.ends_with("thing"));
            assert!(path.is_absolute(), "{} is not absolute", path.display());
        }
    }

    /// The user's places look for a slicer on the user's machine, and a
    /// test's on one of its own (issue 318).
    #[test]
    fn a_slicer_is_looked_for_on_the_users_machine_and_never_by_a_test() {
        let users = crate::slicer::Roots::of_user();
        assert_eq!(Places::resolved().slicer_roots(), &users);
        let scratch = hani_core::testing::Scratch::new("whose-slicer");
        for tests in [Places::of_user(), Places::of_this_test(), Places::under(&scratch)] {
            assert_ne!(tests.slicer_roots(), &users);
        }
    }

    /// Places of a test's own are nobody else's, though the name is the
    /// same, and their folder goes with the last copy (issue 599).
    #[test]
    fn places_of_its_own_go_with_the_last_copy() {
        let (first, second) = (Places::of_its_own("twice"), Places::of_its_own("twice"));
        assert_ne!(first, second);
        let copy = first.clone();
        let root = first.own.as_ref().expect("a folder was made for it").to_path_buf();
        assert!(first.folders().all(|folder| folder.starts_with(&root)));
        drop(first);
        assert!(root.is_dir(), "the folder went before the last copy");
        drop(copy);
        assert!(!root.exists(), "the folder is left");
    }

    /// Settings, data and state must not collide: an autosave sitting next
    /// to the settings would read as a document the user chose to keep,
    /// and a brush beside them as a setting.
    #[test]
    fn the_three_kinds_are_three_places() {
        let user = Places::resolved();
        let (config, data, state) =
            (user.config_file("x"), user.data_file("x"), user.state_file("x"));
        if let (Some(config), Some(state)) = (&config, &state) {
            assert_ne!(config, state);
        }
        if let (Some(config), Some(data)) = (&config, &data) {
            assert_ne!(config, data);
        }
        if let (Some(data), Some(state)) = (&data, &state) {
            assert_ne!(data, state);
        }
    }

    /// Where two kinds would be one directory, the second gets a directory
    /// of its own inside it: macOS, where the platform has one answer for
    /// all three, and any environment that points two variables at one
    /// place.
    #[test]
    fn a_kind_that_would_share_the_settings_directory_is_put_inside_it() {
        let Some(config) = config_directory() else {
            return;
        };
        let shared = config.parent().map(PathBuf::from);
        assert_eq!(apart_from_config(shared, "State"), Some(config.join("State")));
        let elsewhere = absolute("somewhere/else");
        assert_eq!(
            apart_from_config(Some(elsewhere.clone()), "State"),
            Some(elsewhere.join(APPLICATION))
        );
        assert_eq!(apart_from_config(None, "State"), None);
    }

    /// On Linux, where this was developed and the paths are known: the
    /// directories the specification names, when the environment names no
    /// others.
    #[test]
    #[cfg(target_os = "linux")]
    fn on_linux_they_are_where_the_specification_says() {
        let unset = |key: &str| std::env::var_os(key).is_none();
        let Some(home) = dir_spec::home() else {
            return;
        };
        let user = Places::resolved();
        if unset("XDG_CONFIG_HOME") {
            assert_eq!(user.config_file("x"), Some(home.join(".config/hanisculpt/x")));
        }
        if unset("XDG_DATA_HOME") {
            assert_eq!(user.data_file("x"), Some(home.join(".local/share/hanisculpt/x")));
        }
        if unset("XDG_STATE_HOME") {
            assert_eq!(user.state_file("x"), Some(home.join(".local/state/hanisculpt/x")));
        }
    }
}
