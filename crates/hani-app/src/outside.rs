// SPDX-License-Identifier: AGPL-3.0-only

//! What the application starts or opens on the desktop it runs on: a program
//! (the slicer, the build an update put in place) and a file dialog.
//!
//! **In a test build neither gets out.** A program is started only from inside
//! the test's own scratch folder, and no dialog is asked for. What a test
//! builds looks only in its own places, so neither should come this far; this
//! is for the day that is broken, which is also any day somebody takes a mend
//! out to see its test fail. Done to the slicer's search, that opened the real
//! OrcaSlicer on the maintainer's screen, with a test's file in it, for 13
//! hours, and the real file dialog had come up the same way the day before
//! (issue 599). A link has a stop of its own, which a test can ask
//! (`links.rs`).

/// A command that starts the program at `path`; under test, refused unless
/// that is in a scratch folder of this process. The path as it is given: a
/// test links a harmless program into its folder.
pub(crate) fn program(path: &std::path::Path) -> std::io::Result<std::process::Command> {
    #[cfg(test)]
    if !hani_core::testing::Scratch::holds(path) {
        return Err(std::io::Error::other("a test starts nothing outside its scratch folder"));
    }
    Ok(std::process::Command::new(path))
}

/// The platform's file dialog, not yet shown. Under test there is none, and
/// the test that asks for one fails: nobody is there to answer it.
#[cfg_attr(not(test), allow(clippy::disallowed_methods))]
pub(crate) fn file_dialog() -> rfd::AsyncFileDialog {
    #[cfg(test)]
    panic!("a test asked for a file dialog, which would come up on the screen of whoever runs it");
    #[cfg(not(test))]
    rfd::AsyncFileDialog::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hani_core::testing::Scratch;

    /// Only what is in this process's own scratch is started, by the path as
    /// it is given and not by one that climbs out of it; and the slicer and
    /// the new build are both started through this.
    #[test]
    fn a_test_starts_nothing_outside_its_scratch_folder() {
        let folder = Scratch::new("outside");
        let own = folder.join("bin/program");
        assert!(program(&own).is_ok());
        let climbing = folder.join("../program");
        // Nothing is there, so that nothing starts where the stop is missing:
        // this binary, say, would run every test there is.
        let elsewhere = std::env::current_exe().expect("the test binary").join("nothing");
        for outside in [&climbing, &elsewhere, &folder.to_path_buf(), &"true".into()] {
            assert!(program(outside).is_err(), "{} would be started", outside.display());
        }

        let refused = crate::slicer::open(&elsewhere, &folder.join("x.stl")).unwrap_err();
        assert!(refused.contains("outside its scratch folder"), "{refused}");
        let refused = crate::update::apply::relaunch(&elsewhere).expect_err("it was started");
        assert_eq!(refused.tries, 0, "it was tried");
    }

    /// Each way of asking for a file comes to the stop, and not to a dialog.
    #[test]
    fn a_test_that_asks_for_a_file_dialog_fails() {
        use crate::files::{PICTURE, pick, pick_save, pick_several, pick_to_open};
        let stopped = |asked: &mut dyn FnMut()| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(asked)).is_err()
        };
        assert!(stopped(&mut || drop(pollster::block_on(pick(
            Default::default(),
            "A picture",
            PICTURE
        )))));
        assert!(stopped(&mut || drop(pollster::block_on(pick_several(
            Default::default(),
            "Pictures",
            PICTURE
        )))));
        assert!(stopped(&mut || drop(pollster::block_on(pick_to_open(
            Default::default(),
            "Open",
            PICTURE
        )))));
        let save = || pick_save(Default::default(), "Save".into(), "PNG", "png", "a.png".into());
        assert!(stopped(&mut || drop(pollster::block_on(save()))));
    }
}
