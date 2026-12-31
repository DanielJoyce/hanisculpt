// SPDX-License-Identifier: AGPL-3.0-only

//! Where the crash net is written, what a start offers, and what becomes of
//! a net this build refuses (issues 535, 558).
//!
//! The nets are kept in the state folder under [`NET_NAMES`] names:
//! `autosave.hani`, then `autosave-2.hani` and on. A net that reads, left
//! by a session that did not save, stands at its name until the person
//! deals with it: Recover, and the save that follows, or Discard. Until
//! then it is offered, the newest first by the time it was written, and
//! nothing writes over it or removes it: this session writes at the first
//! name that holds nothing. A net put away frees its name, and a net
//! discarded at a name before this session's takes this session's net to
//! it, so the names are used from the first. When every name holds a net,
//! the autosave is off, and the start says so, until Recover or Discard
//! frees a name: the autosave comes on there. A net discarded is not
//! destroyed: it is kept under [`DISCARDED`] beside the nets, which is not
//! a net name and is never offered, until the next Discard replaces it.
//!
//! A net this build refuses, because it will not open or because what is
//! read of it does not read, is the only copy of somebody's work: nothing
//! writes over it or removes it. It is set aside under the first free
//! `autosave-unreadable-N.hani` ([`crate::files::set_aside`]), or found
//! there already kept. When it cannot be taken from its name (every name
//! taken, a folder that takes neither a link nor a rename, an old name
//! that cannot be taken away once a copy is kept), it stays there and
//! holds the name, and the start says where the autosave writes instead. A
//! folder at a net's name is refused where it is and not moved: this code
//! made no folder there. Where a net is left, the folder is asked whether
//! it takes the autosave's part ([`crate::files::takes_a_part`]); one that
//! does not is written nowhere, and nothing is said to be written there:
//! the autosave is off, and the nets that read are still offered.
//!
//! A link at a net's name is refused without being followed, as one that
//! will not read is, and is set aside as a link: the file it names is not
//! the application's, and is neither read as a net nor written through.
//!
//! **A net belongs to the copy that writes it** (issue 569). Two copies of
//! the application may run over one state folder. A copy claims the name it
//! writes at for as long as it writes there, with a lock ([`Lock`]) on a file
//! of its own beside the net, `autosave.lock` for `autosave.hani`; the system
//! lets it go when the copy dies, so a net whose name can be claimed is one
//! that nobody is writing, and is offered. A name that another copy has
//! claimed is passed over as if it were not there: neither offered, written,
//! moved, set aside nor removed. Every look that may lead to one of these is
//! made with the name claimed, and Recover and Discard claim it again as they
//! act, since a copy may have come to it since the start
//! ([`Net::claim_offered`]). The claim goes where the net goes. A folder that
//! takes no lock, as some network drives do not, goes on without any, as
//! before there were claims.
//!
//! Settled at the start, again when Recover or Discard finds the net it
//! was given refused, and again when the timer finds a net it would write
//! over refused. The words said are made here from what was found, not
//! from another line's words.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Once};

use hani_core::ProjectError;

use super::refused_project::BY_AN_OLDER_BUILD;
use super::status::Status;
use crate::files::{Lock, NotLocked, SetAside};

/// The first net's name, in the state folder.
pub(super) const NET: &str = "autosave.hani";

/// How many names the nets are kept under: this session's, and eight left
/// by sessions that did not save and were neither recovered nor discarded.
/// Each start offers what stands, so a ninth is eight starts at which the
/// offer was passed over.
pub(super) const NET_NAMES: u32 = 9;

/// How many times a net that another copy has claimed is asked for again, and
/// how long after the time before. A copy that looks at a net reads its
/// outline, a few hundred bytes. A tenth of a second in all, which a start
/// beside a copy that has work in its net takes longer.
const LOOKS_AGAIN: u32 = 5;
const LOOK_AGAIN_AFTER: std::time::Duration = std::time::Duration::from_millis(20);

/// How many `autosave-unreadable-N.hani` names are tried. A folder holding
/// this many refused nets is a bigger problem than the naming, and spinning
/// here would be worse than leaving the net at its name.
const ASIDE_NAMES: u32 = 99;

/// What the status line says while a net is offered.
const OFFERED: &str = "an autosave from a previous session is in File > Recover";

/// What the status line says when Recover or Discard turned the autosave on.
pub(super) const ON: &str = "autosave is on";

/// Where the net discarded last is kept, beside the nets: not a net name,
/// so never offered, and replaced by the next one discarded. Where a file
/// stands there that is not known for that one, `autosave-discarded-2.hani`
/// and on ([`keep_discarded`]).
pub(super) const DISCARDED: &str = "autosave-discarded.hani";

/// The net name numbered `number`: [`NET`] for the first, and
/// `autosave-N.hani` after it.
pub(super) fn net_name(number: u32) -> String {
    if number == 1 { NET.to_string() } else { format!("autosave-{number}.hani") }
}

/// The number of the net name `path` ends in, if it ends in one.
fn number_of(path: &Path) -> Option<u32> {
    let name = path.file_name()?.to_str()?;
    if name == NET {
        return Some(1);
    }
    let number = name.strip_prefix("autosave-")?.strip_suffix(".hani")?;
    // "02" is not a name this code writes.
    number
        .parse()
        .ok()
        .filter(|number| (2..=NET_NAMES).contains(number) && net_name(*number) == name)
}

/// This copy's claim on a net name.
#[derive(Clone, Debug)]
enum Claim {
    /// Not asked for yet: before the start settles the nets, and while a new
    /// build is being started ([`Net::let_go`]).
    NotAsked,
    /// Held, and let go when the last share of it is dropped. The panic hook
    /// has one (`app/lost_card.rs`).
    Held(Arc<Lock>),
    /// The folder takes no locks, so there is none to hold.
    TakesNone,
}

impl Claim {
    /// Claim the net name `path`, or `None` where another copy has it.
    fn on(path: &Path) -> Option<Self> {
        static SAID: Once = Once::new();
        match Lock::take(&path.with_extension("lock")) {
            Ok(lock) => Some(Self::Held(Arc::new(lock))),
            Err(NotLocked::ByAnother) => None,
            Err(NotLocked::TakesNone(why)) => {
                SAID.call_once(|| {
                    log::warn!("no claim can be laid to {}: {why}", path.display());
                });
                Some(Self::TakesNone)
            }
        }
    }
}

/// A net name that is this session's, and the claim on it.
#[derive(Debug)]
struct Own {
    path: PathBuf,
    claim: Claim,
}

/// The net offered, claimed for as long as Recover or Discard deals with it.
#[derive(Debug)]
pub(super) struct Offered(Own);

impl Offered {
    pub(super) fn path(&self) -> &Path {
        &self.0.path
    }
}

/// Where this session's autosave writes, and the nets that stand.
///
/// Made by [`settle`] and by nothing else in the running application, so
/// that every path in it is a net name in the state folder: what Discard
/// takes away is one of them. This session's own net is never one that
/// stands.
#[derive(Debug)]
pub(crate) struct Net {
    /// Where this session's autosave writes: a name that held nothing, or
    /// none, when the folder takes no write or every name holds a net.
    writes: Option<Own>,
    /// Where it wrote until nothing there could be written any more, while
    /// `writes` is none: the autosave settles its folder again at every
    /// interval, and comes on when it can (issue 702). Claimed still, so that
    /// what is there then is this session's and no other's.
    lost: Option<Own>,
    /// The nets earlier sessions left that read and are not yet recovered
    /// or discarded, the newest first. The first is offered.
    standing: Vec<PathBuf>,
}

impl Net {
    /// Nowhere written and nothing offered: no state folder (the browser
    /// has none).
    pub(crate) const fn off() -> Self {
        Self { writes: None, lost: None, standing: Vec::new() }
    }

    /// Written at `path`, nothing offered: before the start settles it, and
    /// in a test.
    pub(crate) fn at(path: PathBuf) -> Self {
        Self { writes: Some(Own { path, claim: Claim::NotAsked }), ..Self::off() }
    }

    /// Nothing written, and the net at `path` offered: for a test of what
    /// Recover or Discard does with it.
    #[cfg(test)]
    pub(crate) fn offering(path: PathBuf) -> Self {
        Self { standing: vec![path], ..Self::off() }
    }

    /// Where the autosave writes, if anywhere.
    pub(crate) fn written(&self) -> Option<&Path> {
        self.writes.as_ref().map(|own| own.path.as_path())
    }

    /// Where the autosave writes, or tries to again: what it is due for.
    pub(super) fn tried(&self) -> Option<&Path> {
        self.writes.as_ref().or(self.lost.as_ref()).map(|own| own.path.as_path())
    }

    /// Every net that stands, in the order it is offered.
    #[cfg(test)]
    pub(crate) fn standing(&self) -> &[PathBuf] {
        &self.standing
    }

    /// What Recover reads and Discard takes away: the newest net that
    /// stands, if any does.
    pub(crate) fn read(&self) -> Option<&Path> {
        self.standing.first().map(PathBuf::as_path)
    }

    /// The net at `path`, for which there was no memory, goes behind the
    /// others that stand, so that Recover comes to those too: the one now
    /// offered, as a status line names it, where that is another.
    pub(super) fn passed_over(&mut self, path: &Path) -> Option<String> {
        let at = self.standing.iter().position(|standing| standing == path)?;
        let passed = self.standing.remove(at);
        self.standing.push(passed);
        self.read().filter(|next| *next != path).map(crate::files::shown_path)
    }

    /// Whether the name this session writes at is claimed, claiming it if it
    /// was not, and asking again of a folder that took no lock the last time,
    /// which may take one now (issue 823). Not where another copy has come to
    /// it: the nets are to be settled again then.
    pub(super) fn claimed(&mut self) -> bool {
        match &mut self.writes {
            Some(Own { path, claim: claim @ (Claim::NotAsked | Claim::TakesNone) }) => {
                match Claim::on(path) {
                    Some(laid) => {
                        *claim = laid;
                        true
                    }
                    None => false,
                }
            }
            _ => true,
        }
    }

    /// A share of the lock on the name this session writes at, for whoever
    /// may have to let it go from outside an update (`app/lost_card.rs`).
    pub(super) fn lock(&self) -> Option<Arc<Lock>> {
        match &self.writes.as_ref()?.claim {
            Claim::Held(lock) => Some(Arc::clone(lock)),
            Claim::NotAsked | Claim::TakesNone => None,
        }
    }

    /// Let this session's claim go, for the copy about to be started to find
    /// its net and offer it. Let go whoever else has a share of the lock.
    pub(super) fn let_go(&mut self) {
        for own in [&mut self.writes, &mut self.lost].into_iter().flatten() {
            if let Claim::Held(lock) = std::mem::replace(&mut own.claim, Claim::NotAsked) {
                lock.let_go();
            }
        }
    }

    /// The net offered, claimed, for Recover or Discard to deal with: `None`
    /// where none is offered, or where another copy has come to it since it
    /// was looked at, which is then not offered here any more.
    pub(super) fn claim_offered(&mut self) -> Option<Offered> {
        let path = self.standing.first()?.clone();
        let Some(claim) = Claim::on(&path) else {
            self.standing.remove(0);
            return None;
        };
        Some(Offered(Own { path, claim }))
    }

    /// The net `offered`, put away once it is recovered: this session
    /// writes at its name from now on, and the save that follows takes it
    /// away. What the session wrote before is let go by the recovery, and
    /// is taken away here, so that the next start does not offer it. Where
    /// the autosave was off, it comes on at the recovered net's name if the
    /// folder takes a part there; one that does not leaves it off, and the
    /// net to be offered at the next start. Says whether the autosave came
    /// on. The caller has abandoned any write in flight.
    #[must_use]
    pub(super) fn recovered(&mut self, Offered(recovered): Offered) -> bool {
        self.standing.retain(|path| *path != recovered.path);
        match &mut self.writes {
            Some(writes) => {
                // Taken away before its claim goes, which is at the end of
                // this arm.
                let before = std::mem::replace(writes, recovered);
                take_away(&before.path);
                false
            }
            None => self.comes_on_at(recovered),
        }
    }

    /// The net `offered`, put away once it is discarded: its name is free,
    /// and this session's net moves to it if it is the sooner name. A net
    /// that cannot be moved stays where it is, and is written there. Where
    /// the autosave was off, it comes on at the freed name if the folder
    /// takes a part there. Says whether the autosave came on. The caller
    /// has abandoned any write in flight.
    #[must_use]
    pub(super) fn discarded(&mut self, Offered(freed): Offered) -> bool {
        self.standing.retain(|path| *path != freed.path);
        let Some(writes) = &self.writes else {
            return self.comes_on_at(freed);
        };
        if number_of(&freed.path) >= number_of(&writes.path) {
            return false;
        }
        // The move that replaces nothing: whatever came to the freed name
        // since the look is not written over, and the session stays where
        // it is.
        let (from, to) = (&writes.path, &freed.path);
        let moved = match crate::files::set_aside(from, to) {
            Ok(SetAside::Moved) => true,
            Ok(SetAside::Linked(error)) => {
                log::warn!("{} is also at {}: {error}", to.display(), from.display());
                true
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
            Err(error) => {
                log::warn!("could not move {} to {}: {error}", from.display(), to.display());
                false
            }
        };
        if moved {
            self.writes = Some(freed);
        }
        false
    }

    /// The autosave, off, comes on at `freed`, a name put away, if its
    /// folder takes a part. Whether it came on.
    fn comes_on_at(&mut self, freed: Own) -> bool {
        let on = freed.path.parent().is_some_and(crate::files::takes_a_part);
        if on {
            self.writes = Some(freed);
            self.lost = None;
        }
        on
    }
}

/// Keep the net at `path`, discarded, under [`DISCARDED`] beside it, in
/// place of the one discarded before it. Only of that one
/// ([`crate::files::put_over_own`]): what else stands there, a link, a folder
/// or a file not known for it, is left as it is, and the next name is taken.
/// So a Discard is not refused for a file in its way until [`ASIDE_NAMES`] of
/// them are, and one net is kept, however often: but where such a file is
/// taken away later the first name is used again, and the one kept under
/// another stays.
pub(super) fn keep_discarded(path: &Path) -> std::io::Result<()> {
    let mut number = 1;
    loop {
        let name = match number {
            1 => DISCARDED.to_string(),
            _ => format!("autosave-discarded-{number}.hani"),
        };
        match crate::files::put_over_own(path, &path.with_file_name(name)) {
            Err(error)
                if error.kind() == std::io::ErrorKind::AlreadyExists && number < ASIDE_NAMES =>
            {
                number += 1;
            }
            kept => return kept,
        }
    }
}

/// Take away a net this session wrote, if it is there.
fn take_away(path: &Path) {
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => log::warn!("could not take away {}: {error}", path.display()),
    }
}

/// What a look at a net found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Found {
    Nothing,
    Reads,
    Refused(Why),
}

/// Why a net was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Why {
    /// It is there and will not open: no leave to read it.
    WillNotOpen,
    /// It is a link, which is not followed.
    IsALink,
    /// It is a folder, which this code did not make and does not move.
    IsAFolder,
    /// It opens, and its outline, or at Recover the whole of it, does not
    /// read.
    WillNotRead,
    /// An older build wrote it, which is no damage: that build opens it still.
    IsOlder,
}

impl Why {
    /// What is said of a net refused for this.
    pub(super) fn words(self) -> String {
        let what = match self {
            Self::WillNotOpen => "could not be opened",
            Self::WillNotRead => "could not be read",
            Self::IsALink => "is a link",
            Self::IsAFolder => "is a folder",
            Self::IsOlder => {
                return format!("an autosave from a previous session was {BY_AN_OLDER_BUILD}");
            }
        };
        format!("an autosave from a previous session {what}")
    }
}

/// Look at the net at `path`: nothing there, one whose outline reads, or
/// one refused. Only a file not found is nothing; a file that is there and
/// will not open is refused, not taken for absent, and so is a link, which
/// is not followed, and a folder.
///
/// The outline is a header and a node table, a few hundred bytes of a file
/// that may be a gigabyte. What it does not reach is refused by Recover's
/// whole read, which settles the net again.
pub(super) fn look(path: &Path) -> Found {
    match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Found::Nothing,
        Ok(data) if data.is_symlink() => return Found::Refused(Why::IsALink),
        Ok(data) if data.is_dir() => return Found::Refused(Why::IsAFolder),
        _ => {}
    }
    match std::fs::File::open(path) {
        Err(_) => Found::Refused(Why::WillNotOpen),
        Ok(file) => match hani_core::project::read_outline(&mut std::io::BufReader::new(file)) {
            Ok(_) => Found::Reads,
            Err(ProjectError::OlderFile { .. }) => Found::Refused(Why::IsOlder),
            Err(_) => Found::Refused(Why::WillNotRead),
        },
    }
}

/// What became of a refused net.
#[derive(Debug, PartialEq, Eq)]
enum Became {
    /// Set aside here; its old name is free.
    Moved(PathBuf),
    /// A copy kept here; its old name could not be taken away, and holds it
    /// still.
    Linked(PathBuf),
    /// Left at its name: a folder, every name taken, or a folder that took
    /// neither a link nor a rename. Which of these does not say whether
    /// the autosave can be written beside it: a folder that cannot be
    /// written answers that a name is taken before it answers that it
    /// cannot be written, and a file marked not to be moved refuses a
    /// rename in a folder that takes a new file. So the folder is asked
    /// ([`crate::files::takes_a_part`]).
    Left,
}

#[derive(Debug)]
struct Refusal {
    at: PathBuf,
    /// The number of the net name it is at.
    number: u32,
    why: Why,
    became: Became,
}

/// What a name holds once a refused net there has been dealt with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Free,
    Reads,
    /// A refused net is left at it.
    Held,
}

/// The nets settled: where the autosave now writes, what was refused and
/// where it went, and what stands.
#[derive(Debug)]
pub(super) struct Settled {
    pub(super) net: Net,
    refusals: Vec<Refusal>,
    /// Another copy has the name this session wrote at, so the autosave is
    /// not where it was.
    anothers: bool,
}

/// Settle the nets whose names are in `folder`: look at every name with
/// `found`, set aside what is refused with `set_aside`, and say where the
/// autosave writes and what stands. `before` is where this session's
/// autosave writes already, if it does: its net is its own and not offered,
/// and it is written there still while the name is not held. With nowhere to
/// write, that is where it is tried again. The application passes [`look`] and
/// [`crate::files::set_aside`]; Recover and Discard pass a `found` that knows
/// the net they were given was refused.
///
/// Each name is claimed before it is looked at, and one that another copy
/// has claimed is passed over, this session's own with it if it had let its
/// claim go. The claim on the name to be written at is kept. Two copies that
/// start at one moment so never write at one name. A net that another copy
/// has claimed is asked for again a few times, since that copy may only be
/// looking at it (issue 823); one still claimed after that is in use.
pub(super) fn settle(
    folder: &Path,
    before: Net,
    found: impl Fn(&Path) -> Found,
    set_aside: impl Fn(&Path, &Path) -> std::io::Result<SetAside>,
) -> Settled {
    settle_pausing(folder, before, found, set_aside, || std::thread::sleep(LOOK_AGAIN_AFTER))
}

/// [`settle`], with `pause` between the looks at a net that another copy has
/// claimed: a test's door to what the other does meanwhile.
pub(super) fn settle_pausing(
    folder: &Path,
    before: Net,
    found: impl Fn(&Path) -> Found,
    set_aside: impl Fn(&Path, &Path) -> std::io::Result<SetAside>,
    mut pause: impl FnMut(),
) -> Settled {
    let mut refusals = Vec::new();
    let mut own = before.writes.or(before.lost);
    let mut own_is_held = false;
    let mut anothers = false;
    let mut held_by_another = Vec::new();
    let mut free: Option<Own> = None;
    let mut standing: Vec<PathBuf> = Vec::new();
    for number in 1..=NET_NAMES {
        let path = folder.join(net_name(number));
        let ours = own.as_ref().filter(|own| own.path == path).map(|own| own.claim.clone());
        // Nothing to claim it for: nothing is there, and the autosave has a
        // sooner name.
        if ours.is_none() && free.is_some() && found(&path) == Found::Nothing {
            continue;
        }
        let claim = match &ours {
            None | Some(Claim::NotAsked | Claim::TakesNone) => Claim::on(&path),
            Some(claim) => Some(claim.clone()),
        };
        let Some(claim) = claim else {
            if ours.is_some() {
                own = None;
                anothers = true;
            } else if std::fs::symlink_metadata(&path).is_ok() {
                held_by_another.push((number, path));
            }
            continue;
        };
        let place = place(number, &path, found(&path), &set_aside, &mut refusals);
        if ours.is_some() {
            own_is_held = place == Place::Held;
            own = Some(Own { path, claim });
        } else if place == Place::Reads {
            standing.push(path);
        } else if place == Place::Free && free.is_none() {
            free = Some(Own { path, claim });
        }
    }
    // A copy that is only looking lets a name go in a moment; one that writes
    // there has it for as long as it runs. All of them share the pauses.
    for _ in 0..LOOKS_AGAIN {
        if held_by_another.is_empty() {
            break;
        }
        pause();
        held_by_another.retain(|(number, path)| {
            let Some(_claim) = Claim::on(path) else { return true };
            if place(*number, path, found(path), &set_aside, &mut refusals) == Place::Reads {
                standing.push(path.clone());
            }
            false
        });
    }
    // A folder that takes no part is written nowhere, whatever the names
    // hold; a net there that reads is still offered. Asked only where a net
    // was left: where none was, nothing has said the folder refuses, and
    // nothing is said of the autosave.
    let folder_refused = refusals.iter().any(|refusal| refusal.became == Became::Left)
        && !crate::files::takes_a_part(folder);
    let own_is_a_name = own
        .as_ref()
        .is_some_and(|own| own.path.parent() == Some(folder) && number_of(&own.path).is_some());
    let writes = if folder_refused {
        None
    } else if own_is_a_name && !own_is_held {
        own.take()
    } else {
        free
    };
    let lost = if writes.is_none() { own } else { None };
    // The newest first, and between two written at one time the sooner
    // name. A net whose time cannot be read goes last.
    standing.sort_by_cached_key(|path| {
        let written = std::fs::metadata(path).and_then(|data| data.modified()).ok();
        (std::cmp::Reverse(written), number_of(path))
    });
    Settled { net: Net { writes, lost, standing }, refusals, anothers }
}

/// What `path`, the net name numbered `number`, holds once what `found`
/// there has been dealt with: a refused net is set aside, or left, and the
/// refusal noted.
fn place(
    number: u32,
    path: &Path,
    found: Found,
    set_aside: &impl Fn(&Path, &Path) -> std::io::Result<SetAside>,
    refusals: &mut Vec<Refusal>,
) -> Place {
    let why = match found {
        Found::Nothing => return Place::Free,
        Found::Reads => return Place::Reads,
        Found::Refused(why) => why,
    };
    let became = if why == Why::IsAFolder {
        log::warn!("left the folder at {} where it is", path.display());
        Became::Left
    } else {
        kept(path, set_aside)
    };
    let place = match became {
        Became::Moved(_) => Place::Free,
        Became::Linked(_) | Became::Left => Place::Held,
    };
    refusals.push(Refusal { at: path.to_path_buf(), number, why, became });
    place
}

/// Set the refused net at `path` aside under the first free
/// `autosave-unreadable-N.hani` beside it. Named by number rather than by
/// time, so that a test can say the name it lands on. A name that already
/// holds this very file (a copy kept by an earlier settle whose old name
/// could not be taken away) is that copy, and no other is made: every name
/// is looked at for it first, so that a copy at a later name is found
/// though a sooner one is free.
fn kept(path: &Path, set_aside: &impl Fn(&Path, &Path) -> std::io::Result<SetAside>) -> Became {
    let aside = |number: u32| path.with_file_name(format!("autosave-unreadable-{number}.hani"));
    if let Some(copy) =
        (1..=ASIDE_NAMES).map(aside).find(|copy| crate::files::same_file(path, copy))
    {
        log::warn!("a refused autosave is kept already as {}", copy.display());
        return Became::Linked(copy);
    }
    for number in 1..=ASIDE_NAMES {
        let aside = aside(number);
        match set_aside(path, &aside) {
            Ok(SetAside::Moved) => {
                log::warn!("kept a refused autosave as {}", aside.display());
                return Became::Moved(aside);
            }
            Ok(SetAside::Linked(why)) => {
                log::warn!(
                    "kept a refused autosave as {}, and could not take away {}: {why}",
                    aside.display(),
                    path.display()
                );
                return Became::Linked(aside);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                log::error!("could not set {} aside: {error}", path.display());
                return Became::Left;
            }
        }
    }
    log::error!(
        "could not set {} aside: autosave-unreadable-1 to {ASIDE_NAMES} are taken",
        path.display()
    );
    Became::Left
}

impl Settled {
    /// What the start says of the nets, if anything: each refusal and where
    /// it went, where the autosave writes if a refused net holds a name
    /// before it or another copy has come to its own, that it is off, and that
    /// a net is offered.
    pub(super) fn said_at_start(&self) -> Status {
        let mut said = Vec::new();
        for refusal in &self.refusals {
            said.push(refusal.why.words());
            said.push(refusal.became.words(&refusal.at));
        }
        said.extend(self.after_refusals());
        let said = said.join("; ");
        let refused = !self.refusals.is_empty() || self.net.written().is_none();
        if refused { Status::refused(said) } else { Status::told(said) }
    }

    /// What follows Recover's or Discard's refusal, which has said what was
    /// refused, and a restart's that did not start: where it went, and where
    /// the autosave writes.
    pub(super) fn said_after_refusal(&self) -> String {
        let mut said: Vec<String> =
            self.refusals.iter().map(|refusal| refusal.became.words(&refusal.at)).collect();
        said.extend(self.after_refusals());
        said.iter().map(|words| format!("; {words}")).collect()
    }

    fn after_refusals(&self) -> Vec<String> {
        let mut said = Vec::new();
        match self.net.written() {
            None => said.push("autosave is off".to_string()),
            Some(path) => {
                let at = number_of(path);
                let passed_over = self.refusals.iter().any(|refusal| {
                    !matches!(refusal.became, Became::Moved(_)) && Some(refusal.number) < at
                });
                if self.anothers || passed_over {
                    said.push(format!("autosaving to {}", crate::files::shown_path(path)));
                }
            }
        }
        said.extend(offered(&self.net));
        said
    }
}

/// What the status line says when another copy has come to the net offered
/// since it was looked at.
pub(super) const ANOTHERS: &str = "another copy of HaniSculpt has that autosave";

/// What is said of the nets that stand: that one is offered, if one is.
pub(super) fn offered(net: &Net) -> Option<String> {
    net.read().map(|_| OFFERED.to_string())
}

impl Became {
    fn words(&self, at: &Path) -> String {
        match self {
            Self::Moved(aside) | Self::Linked(aside) => {
                format!("kept as {}", crate::files::shown_path(aside))
            }
            Self::Left => format!("left as {}", crate::files::shown_path(at)),
        }
    }
}
