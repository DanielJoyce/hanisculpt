// SPDX-License-Identifier: AGPL-3.0-only

//! Where the crash net is written, and what becomes of one this build
//! refuses (issue 535).
//!
//! The net is `autosave.hani` in the state folder. One this build refuses,
//! because it will not open or because what is read of it does not read, is
//! the only copy of somebody's work: nothing writes over it or removes it.
//! It is set aside under the first free `autosave-unreadable-N.hani`
//! ([`crate::files::set_aside`]), or found there already kept. When it
//! cannot be taken from its name (every name taken, a folder that takes
//! neither a link nor a rename, an old name that cannot be taken away once
//! a copy is kept), it stays there, and the autosave writes beside it, at
//! `autosave-beside.hani`: [`Net::Beside`]. When a net there is refused and
//! stays too, the autosave is off for the session: [`Net::Off`]. Where a
//! net is left, the folder is asked whether it takes the autosave's part
//! ([`crate::files::takes_a_part`]); one that does not is written nowhere,
//! and nothing is said to be written there: the autosave is off, and a net
//! that reads is still offered ([`Net::ReadOnly`]).
//!
//! A link at a net's name is refused without being followed, as one that
//! will not read is, and is set aside as a link: the file it names is not
//! the application's, and is neither read as a net nor written through.
//!
//! What a start offers, in order: the net at its own name if it reads; if
//! that name is free, the net beside it if it reads. A net beside one that
//! reads is left where it is, not offered, and not written; it is offered
//! once the one at the net's name is saved or set aside. Neither is lost.
//!
//! Settled at the start, again when Recover refuses the net it read, and
//! again when the timer finds a net it would write over refused. The words
//! said are made here from what was found, not from another line's words.

use std::path::{Path, PathBuf};

use crate::files::SetAside;

/// The net's own name, in the state folder.
pub(super) const NET: &str = "autosave.hani";

/// Where the autosave writes while a refused net is left at [`NET`].
const BESIDE: &str = "autosave-beside.hani";

/// How many `autosave-unreadable-N.hani` names are tried. A folder holding
/// this many refused nets is a bigger problem than the naming, and spinning
/// here would be worse than leaving the net at its name.
const ASIDE_NAMES: u32 = 99;

/// Where the autosave writes, and what Recover reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Net {
    /// Nowhere, and nothing offered: no state folder (the browser has
    /// none), a refused net left at each of the two names, or a folder that
    /// takes no write and holds no net that reads.
    Off,
    /// At this path: the net's own name or, while that is free, the name
    /// beside it, where a net from an earlier session reads.
    At(PathBuf),
    /// At this path, beside a refused net left at the net's own name, which
    /// is not written, removed or offered.
    Beside(PathBuf),
    /// Nowhere is written, in a folder that takes no part; Recover reads
    /// the net at this path, which reads.
    ReadOnly(PathBuf),
}

impl Net {
    /// Where the autosave writes, if anywhere.
    pub(crate) fn written(&self) -> Option<&Path> {
        match self {
            Self::Off | Self::ReadOnly(_) => None,
            Self::At(path) | Self::Beside(path) => Some(path),
        }
    }

    /// What Recover reads, if anything.
    pub(crate) fn read(&self) -> Option<&Path> {
        match self {
            Self::Off => None,
            Self::At(path) | Self::Beside(path) | Self::ReadOnly(path) => Some(path),
        }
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
    /// It is there and will not open: no leave to read it, or a folder.
    WillNotOpen,
    /// It is a link, which is not followed.
    IsALink,
    /// It opens, and its outline, or at Recover the whole of it, does not
    /// read.
    WillNotRead,
}

/// Look at the net at `path`: nothing there, one whose outline reads, or
/// one refused. Only a file not found is nothing; a file that is there and
/// will not open is refused, not taken for absent, and so is a link, which
/// is not followed.
///
/// The outline is a header and a node table, a few hundred bytes of a file
/// that may be a gigabyte. What it does not reach is refused by Recover's
/// whole read, which settles the net again.
pub(super) fn look(path: &Path) -> Found {
    match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Found::Nothing,
        Ok(data) if data.is_symlink() => return Found::Refused(Why::IsALink),
        _ => {}
    }
    match std::fs::File::open(path) {
        Err(_) => Found::Refused(Why::WillNotOpen),
        Ok(file) => match hani_core::project::read_outline(&mut std::io::BufReader::new(file)) {
            Ok(_) => Found::Reads,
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
    /// Left at its name: every name taken, or the folder took neither a
    /// link nor a rename. Which of the two does not say whether the
    /// autosave can be written beside it: a folder that cannot be written
    /// answers that a name is taken before it answers that it cannot be
    /// written, and a file marked not to be moved refuses a rename in a
    /// folder that takes a new file. So the folder is asked
    /// ([`crate::files::takes_a_part`]).
    Left,
}

#[derive(Debug)]
struct Refusal {
    at: PathBuf,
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

/// The net settled: where the autosave now writes, what was refused and
/// where it went, and whether what Recover reads is a net that reads.
#[derive(Debug)]
pub(super) struct Settled {
    pub(super) net: Net,
    refusals: Vec<Refusal>,
    offered: bool,
}

/// Settle the net whose own name is in `folder`: look at both names with
/// `found`, set aside what is refused with `set_aside`, and say where the
/// autosave writes. The application passes [`look`] and
/// [`crate::files::set_aside`]; Recover passes a `found` that knows the net
/// it read was refused.
pub(super) fn settle(
    folder: &Path,
    found: impl Fn(&Path) -> Found,
    set_aside: impl Fn(&Path, &Path) -> std::io::Result<SetAside>,
) -> Settled {
    let own = folder.join(NET);
    let beside = folder.join(BESIDE);
    let mut refusals = Vec::new();
    let at_own = place(&own, found(&own), &set_aside, &mut refusals);
    let at_beside = place(&beside, found(&beside), &set_aside, &mut refusals);
    // A folder that takes no part is written nowhere, whatever the names
    // hold; a net there that reads is still offered. Asked only where a net
    // was left: where none was, nothing has said the folder refuses, and
    // nothing is said of the autosave.
    let folder_refused = refusals.iter().any(|refusal| refusal.became == Became::Left)
        && !crate::files::takes_a_part(folder);
    let (net, offered) = match (at_own, at_beside) {
        (Place::Reads, _) if folder_refused => (Net::ReadOnly(own), true),
        (_, Place::Reads) if folder_refused => (Net::ReadOnly(beside), true),
        _ if folder_refused => (Net::Off, false),
        (Place::Reads, _) => (Net::At(own), true),
        (Place::Free, Place::Reads) => (Net::At(beside), true),
        (Place::Free, Place::Free | Place::Held) => (Net::At(own), false),
        (Place::Held, Place::Reads) => (Net::Beside(beside), true),
        (Place::Held, Place::Free) => (Net::Beside(beside), false),
        (Place::Held, Place::Held) => (Net::Off, false),
    };
    Settled { net, refusals, offered }
}

/// What `path` holds once what `found` there has been dealt with: a refused
/// net is set aside, and the refusal noted.
fn place(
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
    let became = kept(path, set_aside);
    let place = match became {
        Became::Moved(_) => Place::Free,
        Became::Linked(_) | Became::Left => Place::Held,
    };
    refusals.push(Refusal { at: path.to_path_buf(), why, became });
    place
}

/// Set the refused net at `path` aside under the first free
/// `autosave-unreadable-N.hani` beside it. Named by number rather than by
/// time, so that a test can say the name it lands on. A name that already
/// holds this very file (a copy kept by an earlier settle whose old name
/// could not be taken away) is that copy, and no other is made.
fn kept(path: &Path, set_aside: &impl Fn(&Path, &Path) -> std::io::Result<SetAside>) -> Became {
    for number in 1..=ASIDE_NAMES {
        let aside = path.with_file_name(format!("autosave-unreadable-{number}.hani"));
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
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                if crate::files::same_file(path, &aside) {
                    log::warn!("a refused autosave is kept already as {}", aside.display());
                    return Became::Linked(aside);
                }
            }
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
    /// What the start says of the net, if anything: each refusal and where
    /// it went, where the autosave writes if not at its own name, and that
    /// a net is offered.
    pub(super) fn said_at_start(&self) -> Option<String> {
        let mut said = Vec::new();
        for refusal in &self.refusals {
            said.push(format!(
                "an autosave from a previous session {}",
                match refusal.why {
                    Why::WillNotOpen => "could not be opened",
                    Why::WillNotRead => "could not be read",
                    Why::IsALink => "is a link",
                }
            ));
            said.push(refusal.became.words(&refusal.at));
        }
        said.extend(self.after_refusals());
        (!said.is_empty()).then(|| said.join("; "))
    }

    /// What follows Recover's refusal, which has said what was refused:
    /// where it went, and where the autosave writes.
    pub(super) fn said_after_refusal(&self) -> String {
        let mut said: Vec<String> =
            self.refusals.iter().map(|refusal| refusal.became.words(&refusal.at)).collect();
        said.extend(self.after_refusals());
        said.iter().map(|words| format!("; {words}")).collect()
    }

    fn after_refusals(&self) -> Vec<String> {
        let mut said = Vec::new();
        match &self.net {
            Net::At(_) => {}
            Net::Beside(path) => {
                said.push(format!("autosaving to {}", crate::files::shown_path(path)));
            }
            Net::Off | Net::ReadOnly(_) => said.push("autosave is off".to_string()),
        }
        if self.offered {
            said.push("an autosave from a previous session is in File > Recover".to_string());
        }
        said
    }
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
