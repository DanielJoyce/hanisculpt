// SPDX-License-Identifier: AGPL-3.0-only

//! Saves over a few files, on a disk that holds some back and lets them go in
//! any order (`app/saving.rs`, issue 747). Whatever was done meanwhile, a file
//! that is opened has the newest work saved to it, and once all has landed so
//! has every file, a document's file is the last it was saved to, and one that
//! is marked as saved is in it.
//!
//! One rule over random runs, and with it the runs that broke it.

use iced_runtime::futures::BoxStream;
use iced_runtime::futures::futures::StreamExt;
use proptest::prelude::*;
use std::sync::OnceLock;
use std::task::{Context, Poll, Waker};

use super::closing::{a_long_wait, until_the_card};
use super::*;
use crate::app::pressing::{Screen, stands_down};
use crate::app::save_waits::SaveWaits;
use crate::app::saving::WaitedFor;

/// How many ways there are to name a file: the last is the first one's, by a
/// link to its folder (by the same name where a link is not to be had).
const NAMES: usize = 3;

/// One thing done. A file is by its place in [`Run::names`].
#[derive(Debug, Clone, Copy)]
enum Does {
    Stroke,
    /// *Save*, if the document has a file.
    Save,
    SaveAs(usize),
    New,
    /// One of the recent files.
    Open(usize),
    /// The chooser, and what was chosen in it.
    Choose(Option<usize>),
    /// *Go on without waiting*, if it is offered.
    GoOn,
    /// The disk stops answering, before the next thing written.
    Hold,
    /// It answers one of the threads it holds.
    LetGo(usize),
    /// It has answered the saves that nothing holds.
    Answered,
}

/// The disk, held for one writing thread.
struct Held {
    _back: HeldBack,
    /// How many saves were asked for when that thread was left to itself.
    left_at: Option<u64>,
}

/// The two files there are at first, and their digests: made once, since they
/// are the same for every run.
fn at_first() -> &'static [(Vec<u8>, u64); 2] {
    static FILES: OnceLock<[(Vec<u8>, u64); 2]> = OnceLock::new();
    FILES.get_or_init(|| {
        let folder = Scratch::new("any-order-files");
        [30.0, 35.0].map(|radius| {
            let path = folder.join("ball.hani");
            with_ball(radius).save_project(&path);
            (std::fs::read(&path).expect("the file saved"), in_file(&path))
        })
    })
}

struct Run {
    it: Running,
    names: [PathBuf; NAMES],
    /// What was last saved to each file, the third being the first.
    newest: [u64; 2],
    /// The document last saved, and the file it was saved to: that is its file.
    last_saved: Option<(u64, usize)>,
    disk: Vec<Held>,
    tasks: Vec<BoxStream<Action<Message>>>,
    /// The file to choose, from *Open* until the chooser is up.
    to_choose: Option<Option<usize>>,
    /// Whether the prompt is answered with Save, where there is a file.
    saves_at_the_prompt: bool,
    strokes: u8,
    /// The files of the saves asked for since the last were left to
    /// themselves, and of those that were left while the disk holds any.
    since: Vec<usize>,
    behind: Vec<usize>,
}

impl Run {
    fn new(saves_at_the_prompt: bool) -> Self {
        let it = Running::new("any-order");
        let real = it.folder.join("real");
        std::fs::create_dir_all(&real).expect("a folder");
        #[cfg(unix)]
        let link = {
            let link = it.folder.join("link");
            std::os::unix::fs::symlink(&real, &link).expect("a link to it");
            link
        };
        #[cfg(not(unix))]
        let link = real.clone();
        let names = [real.join("a.hani"), real.join("b.hani"), link.join("a.hani")];
        for (name, (file, _)) in names.iter().zip(at_first()) {
            std::fs::write(name, file).expect("a file there is at first");
        }
        let newest = at_first().each_ref().map(|(_, digest)| *digest);
        Self {
            it,
            names,
            newest,
            last_saved: None,
            disk: Vec::new(),
            tasks: Vec::new(),
            to_choose: None,
            saves_at_the_prompt,
            strokes: 0,
            since: Vec::new(),
            behind: Vec::new(),
        }
    }

    /// Which of the files is at `path`.
    fn which(&self, path: &Path) -> usize {
        self.names.iter().position(|name| name == path).expect("one of the files") % 2
    }

    fn saved_to(&mut self, path: &Path) {
        let which = self.which(path);
        self.newest[which] = digest(&self.it.app);
        self.last_saved = Some((self.it.app.document, which));
        self.since.push(which);
    }

    /// Whether the chooser that was asked for is up.
    fn chooser_is_up(&self) -> bool {
        let app = &self.it.app;
        let held = app.saves.held().iter();
        self.to_choose.is_some()
            && !held
                .clone()
                .any(|message| matches!(message, Message::Document(DocumentMessage::OpenRequested)))
            && !matches!(app.confirm, Some(PendingAction::Open))
    }

    fn send(&mut self, message: Message) {
        let asks = matches!(message, Message::Document(DocumentMessage::OpenRequested));
        let was_up = !asks && self.chooser_is_up();
        let task = self.it.app.update(message);
        // What puts the chooser up is not run. What else is in it is word of
        // the saves, and they are looked at in any case.
        if (was_up || !self.chooser_is_up())
            && let Some(answers) = iced_runtime::task::into_stream(task)
        {
            self.tasks.push(answers.boxed());
        }
        self.what_was_opened_is_the_newest();
    }

    /// The rule for a file opened: it was not read before a save landed there.
    fn what_was_opened_is_the_newest(&self) {
        let app = &self.it.app;
        if app.status.starts_with("opened ") && !app.document_unsaved() {
            let path = app.project_path.as_deref().expect("it was opened from a file");
            assert_eq!(digest(app), self.newest[self.which(path)], "older: {}", app.status);
        }
    }

    /// The answers there are, sent back. None is waited for.
    fn hear_the_tasks(&mut self) -> bool {
        let mut heard = Vec::new();
        let mut idle = Context::from_waker(Waker::noop());
        self.tasks.retain_mut(|answers| {
            loop {
                match answers.as_mut().poll_next(&mut idle) {
                    Poll::Ready(Some(Action::Output(message))) => heard.push(message),
                    Poll::Ready(Some(_)) => {}
                    Poll::Ready(None) => return false,
                    Poll::Pending => return true,
                }
            }
        });
        let any = !heard.is_empty();
        heard.into_iter().for_each(|message| self.send(message));
        any
    }

    /// Everything that comes of what was done, as far as the disk lets it, the
    /// prompt and the chooser answered as they come up.
    fn settle(&mut self) {
        self.send(Message::Save(SaveMessage::Answered));
        loop {
            let app = &self.it.app;
            let mut held = app.saves.held().iter();
            let asks = app.confirm.is_some()
                && !app.saves.go_on()
                && !held.any(|message| {
                    matches!(message, Message::Save(SaveMessage::ConfirmAnswered(_)))
                });
            if asks {
                let target = app.project_path.clone().filter(|_| self.saves_at_the_prompt);
                if let Some(path) = &target {
                    self.saved_to(path);
                }
                let choice = target.map_or(ConfirmChoice::Discard, |_| ConfirmChoice::Save);
                self.send(Message::Save(SaveMessage::ConfirmAnswered(choice)));
            } else if self.chooser_is_up() {
                let chosen = self.to_choose.take().flatten().map(|file| self.names[file].clone());
                self.send(Message::Document(DocumentMessage::OpenChosen(chosen)));
            } else if !self.hear_the_tasks() {
                return;
            }
        }
    }

    fn save_as(&mut self, path: PathBuf) {
        self.saved_to(&path);
        self.send(Message::Save(SaveMessage::Chosen(Some(path))));
    }

    /// Nobody can go on before something has waited [`PATIENCE`], and here it
    /// is done at once. A save that comes late knows a later one's file by its
    /// length and by its time, to two seconds: a file from before the wait, of
    /// the run's first or of a save that is forgotten, is not to have the time
    /// of one saved after it.
    ///
    /// [`PATIENCE`]: crate::app::save_waits::PATIENCE
    fn have_waited(&self) {
        let before = std::time::SystemTime::now() - Duration::from_secs(60);
        for name in &self.names[..2] {
            let file = std::fs::File::options().write(true).open(name).expect("the file");
            file.set_modified(before).expect("its time");
        }
    }

    fn does(&mut self, does: Does) {
        match does {
            // The prompt, answered with Save, is up until that is down.
            Does::Stroke if self.it.app.modal_open() => {}
            Does::Stroke => {
                self.strokes += 1;
                let around = f32::from(self.strokes) * 2.4;
                let aside = iced::Vector::new(around.cos(), around.sin()) * 25.0;
                let before = digest(&self.it.app);
                press(&mut self.it.app, centre_of_viewport() + aside);
                release(&mut self.it.app);
                assert_ne!(digest(&self.it.app), before, "the stroke changed nothing");
            }
            Does::Save => {
                if let Some(path) = self.it.app.project_path.clone() {
                    self.save_as(path);
                }
            }
            Does::SaveAs(file) => self.save_as(self.names[file].clone()),
            Does::New => self.send(Message::Document(DocumentMessage::NewSculpt)),
            Does::Open(file) => {
                self.send(Message::Document(DocumentMessage::OpenRecent(self.names[file].clone())))
            }
            Does::Choose(file) => {
                self.to_choose = Some(file);
                self.send(Message::Document(DocumentMessage::OpenRequested));
            }
            Does::GoOn => {
                let were = self.it.app.saves.under_way();
                let first = !self.it.app.saves.any_left();
                if self.it.app.saves.waits != SaveWaits::Not {
                    self.it.app.saves.waits = SaveWaits::Answerable;
                    self.send(Message::Save(SaveMessage::WaitAnswered(WaitChoice::GoOn)));
                    // Where it is not offered, the card is put away.
                    self.send(Message::Save(SaveMessage::WaitAnswered(WaitChoice::Wait)));
                }
                if were && !self.it.app.saves.under_way() {
                    if first {
                        self.have_waited();
                    }
                    self.behind.append(&mut self.since);
                    let asked = self.it.app.saves.asked();
                    for held in self.disk.iter_mut().filter(|held| held.left_at.is_none()) {
                        held.left_at = Some(asked);
                    }
                }
            }
            Does::Hold => {
                self.disk.push(Held { _back: HeldBack::of(&self.it.app), left_at: None });
            }
            Does::LetGo(held) if held < self.disk.len() => {
                let let_go = self.disk.remove(held).left_at;
                // Those that nothing holds any more are down: the later
                // threads wait for no more than the earlier ones.
                match let_go {
                    Some(asked)
                        if self
                            .disk
                            .iter()
                            .all(|held| held.left_at.is_none_or(|at| at > asked)) =>
                    {
                        self.it.app.saves.wait_for_those_left_of(asked);
                    }
                    None if self.disk.is_empty() => {
                        self.it.app.autosave.writer.settle_or_fail();
                    }
                    _ => {}
                }
            }
            Does::LetGo(_) => {}
            // One to a file that a held save is still to reach waits for that.
            Does::Answered => {
                let held = self.disk.iter().any(|held| held.left_at.is_none());
                if !held && !self.since.iter().any(|file| self.behind.contains(file)) {
                    self.it.app.autosave.writer.settle_or_fail();
                }
            }
        }
        self.settle();
        if self.disk.is_empty() {
            self.behind.clear();
        }
    }

    /// The disk answers everything, and what waited for it is done.
    fn ends(&mut self) {
        self.disk.clear();
        loop {
            self.it.app.saves.wait_for_those_left();
            self.it.app.autosave.writer.settle_or_fail();
            self.settle();
            let saves = &self.it.app.saves;
            if !saves.under_way() && !saves.any_left() {
                break;
            }
        }
        let app = &self.it.app;
        assert!(app.saves.held().is_empty(), "never done: {:?}", app.saves.held());
        assert_eq!(app.saves.waits, SaveWaits::Not);
        assert_eq!(app.saves.file_waited_for(), None);
        for (name, newest) in self.names.iter().zip(self.newest) {
            assert_eq!(in_file(name), newest, "{name:?} has older work: {}", app.status);
        }
        if let Some((_, file)) = self.last_saved.filter(|(document, _)| *document == app.document) {
            let path = app.project_path.as_deref().expect("it was saved to a file");
            assert_eq!(self.which(path), file, "not where it was last saved: {}", app.status);
        }
        if let Some(path) = app.project_path.as_deref().filter(|_| !app.document_unsaved()) {
            assert_eq!(digest(app), self.newest[self.which(path)], "{path:?}: {}", app.status);
        }
    }
}

/// `run`, to its end: what the document's file is then, and what is said.
fn after(run: &[Does]) -> (Option<PathBuf>, String) {
    let mut it = Run::new(false);
    run.iter().for_each(|&does| it.does(does));
    it.ends();
    let app = &it.it.app;
    let file = app.project_path.as_ref().map(|path| path.strip_prefix(&*it.it.folder).unwrap());
    (file.map(Path::to_path_buf), app.status.to_string())
}

fn one_thing() -> impl Strategy<Value = Does> {
    prop_oneof![
        3 => Just(Does::Stroke),
        2 => Just(Does::Save),
        3 => (0..NAMES).prop_map(Does::SaveAs),
        2 => Just(Does::New),
        3 => (0..NAMES).prop_map(Does::Open),
        2 => proptest::option::of(0..NAMES).prop_map(Does::Choose),
        3 => Just(Does::GoOn),
        3 => Just(Does::Hold),
        2 => (0..2usize).prop_map(Does::LetGo),
        2 => Just(Does::Answered),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 16, ..ProptestConfig::default() })]

    #[test]
    fn the_newest_work_is_what_is_in_a_file(
        run in proptest::collection::vec(one_thing(), 4..14),
        saves_at_the_prompt in any::<bool>(),
        // Half begin with a save left to itself: chance seldom comes to one.
        left in proptest::option::of(0..NAMES),
    ) {
        let mut it = Run::new(saves_at_the_prompt);
        let first = left.map(|file| {
            [Does::Hold, Does::SaveAs(file), Does::Choose(None), Does::GoOn]
        });
        first.into_iter().flatten().chain(run).for_each(|does| it.does(does));
        it.ends();
    }
}

/// The review's first: a save left to itself lands after a later save of the
/// document in another file. The document stays in that one.
#[test]
fn a_save_left_takes_no_document_from_a_later_file() {
    use Does::{Answered, Choose, GoOn, Hold, LetGo, SaveAs, Stroke};
    let to_the_end = [Hold, SaveAs(0), Choose(None), GoOn, Stroke, SaveAs(1), Answered, LetGo(0)];
    let (file, said) = after(&to_the_end);
    assert_eq!(file.as_deref(), Some(Path::new("real/b.hani")), "{said}");
    assert!(said.starts_with("saved ") && said.contains("b.hani"), "{said}");
    // Nor where both are heard at once.
    let (file, said) = after(&to_the_end[..6]);
    assert_eq!(file.as_deref(), Some(Path::new("real/b.hani")), "{said}");
}

/// The review's second: a save to the file by another name comes after it.
#[test]
fn a_save_left_does_not_land_over_a_later_one_by_a_link() {
    use Does::{GoOn, Hold, New, SaveAs, Stroke};
    after(&[Hold, SaveAs(0), New, GoOn, Stroke, SaveAs(2)]);
    after(&[Hold, SaveAs(2), New, GoOn, Stroke, SaveAs(0)]);
}

/// The review's third: the file is opened again before the save is down.
#[test]
fn a_file_that_a_save_has_still_to_reach_is_opened_once_it_has() {
    use Does::{Choose, GoOn, Hold, New, Open, SaveAs, Stroke};
    for opens in [Open(0), Open(2), Choose(Some(0))] {
        for before in [vec![], vec![New, GoOn, Stroke]] {
            let run = [vec![Hold, SaveAs(0)], before, vec![opens, GoOn]].concat();
            let (file, said) = after(&run);
            assert!(file.is_some_and(|file| file.ends_with("a.hani")), "{run:?}: {said}");
            assert!(said.starts_with("opened "), "{run:?}: {said}");
        }
    }
}

/// Such an Open is put aside by whatever else is asked for, and that is not
/// held by the save.
#[test]
fn another_document_puts_aside_the_open_that_waits() {
    for chosen in [false, true] {
        let mut run = Run::new(false);
        [Does::Hold, Does::SaveAs(0), Does::Choose(None), Does::GoOn]
            .into_iter()
            .for_each(|does| run.does(does));
        assert!(run.it.app.unsaved, "it is in no file yet");
        run.does(if chosen { Does::Choose(Some(0)) } else { Does::Open(0) });
        assert_eq!(run.it.app.saves.held().len(), 1, "{}", run.it.app.status);
        assert_eq!(run.it.app.saves.file_waited_for(), Some(WaitedFor::ASave(&run.names[0])));
        run.does(Does::Open(1));
        assert_eq!(run.it.app.project_path.as_ref(), Some(&run.names[1]), "{}", run.it.app.status);
        assert!(run.it.app.saves.held().is_empty() && run.it.app.saves.any_left());
        run.ends();
        assert_eq!(run.it.app.project_path.as_ref(), Some(&run.names[1]), "{}", run.it.app.status);
    }
}

/// If the save fails, what waited for it goes on: the file is opened as it is,
/// and the failure is said beside it.
#[test]
fn a_file_the_save_did_not_reach_is_opened_as_it_is() {
    let mut run = Run::new(false);
    let path = run.names[0].clone();
    [Does::Hold, Does::SaveAs(0), Does::New, Does::GoOn, Does::Open(0)]
        .into_iter()
        .for_each(|does| run.does(does));
    // In the way until the save has failed, and then the older file again.
    let older = std::fs::read(&path).expect("the file is there");
    block_the_rename(&path);
    run.disk.clear();
    run.it.app.saves.wait_for_those_left();
    std::fs::remove_dir_all(&path).expect("what is in the way");
    std::fs::write(&path, older).expect("the older file");
    run.newest[0] = in_file(&path);
    run.ends();
    let app = &run.it.app;
    assert_eq!(app.project_path.as_ref(), Some(&path), "{}", app.status);
    assert!(
        app.status.starts_with("opened ") && app.status.contains("; could not "),
        "{}",
        app.status
    );
}

/// The card of an Open that waits for its own file offers nothing but to wait.
#[test]
fn the_card_of_a_file_still_to_be_written_does_not_offer_to_go_on() {
    if stands_down("the card of an open that waits for its file") {
        return;
    }
    let mut it = Running::new("its-file-card");
    let path = it.path.clone();
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    it.send(Message::Document(DocumentMessage::NewSculpt));
    a_long_wait(&mut it);
    it.send(Message::Save(SaveMessage::WaitAnswered(WaitChoice::GoOn)));
    let new = digest(&it.app);
    it.send(Message::Document(DocumentMessage::OpenRecent(path.clone())));
    assert!(it.app.status.starts_with("waiting for "), "{}", it.app.status);
    until_the_card(&mut it);
    let words = Screen::of(it.app.view()).words();
    let shows = |said: &str| words.iter().any(|(word, _)| word == said);
    let file = crate::files::shown_path(&path);
    assert!(shows(&format!("Not written yet: {file}. It opens once it is written.")), "{words:?}");
    assert!(shows("Keep waiting") && !shows("Go on without waiting"), "{words:?}");
    // Nor by a message that comes late.
    it.app.saves.waits = SaveWaits::Answerable;
    it.send(Message::Save(SaveMessage::WaitAnswered(WaitChoice::GoOn)));
    assert_eq!(digest(&it.app), new, "the older file was opened");
    it.send(Message::Save(SaveMessage::WaitAnswered(WaitChoice::Wait)));
    assert!(!it.app.offers_to_go_on());
    // Asked again, it is up at once.
    it.send(Message::Document(DocumentMessage::OpenRecent(path.clone())));
    assert!(it.app.offers_to_go_on() && it.app.saves.held().len() == 1);
    drop(held);
    it.run();
    assert_eq!(it.app.project_path, Some(path), "{}", it.app.status);
    assert!(it.app.status.starts_with("opened "), "{}", it.app.status);
}
