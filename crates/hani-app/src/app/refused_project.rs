// SPDX-License-Identifier: AGPL-3.0-only

//! What the status line says when a `.hani` file is refused.
//!
//! The engine refuses a file with a [`ProjectError`] and has no words for
//! it (`docs/guidelines/core.md`); these are the words, one arm a refusal,
//! so a new refusal does not compile until it has some. Every door that
//! opens or writes a project says them: Open, the recovery file, a model
//! of the library and a shelf's thumbnail (issue 436). A read refused for
//! what the machine can spare has words of its own (`read_room.rs`).

use hani_core::{Charged, ProjectError, Section};

use super::gigabytes::Gigabytes;

/// What a file is that an older build wrote. An autosave of one's says it too
/// (`app/net.rs`).
pub(crate) const BY_AN_OLDER_BUILD: &str = "made by an older build";

/// The words for a refused or failed project file, after
/// `could not read <file>: ` or `could not write <file>: `. A refusal both a read and a
/// write can give says what a file may hold, not what this build reads.
pub(crate) fn words(error: &ProjectError) -> String {
    words_where(error, (!super::in_browser::BROWSER).then(super::ceiling::most))
}

/// [`words`] where the memory ceiling can be raised as far as `most` bytes, or
/// nowhere, as in a browser (`in_browser.rs`).
fn words_where(error: &ProjectError, most: Option<u64>) -> String {
    match error {
        ProjectError::Io(error) => error.to_string(),
        ProjectError::NotAHaniFile => "this is not a HaniSculpt file".into(),
        ProjectError::OlderFile { .. } => {
            format!("{BY_AN_OLDER_BUILD}; this build cannot open it")
        }
        ProjectError::NewerFile { .. } => "made by a newer build; this build cannot open it".into(),
        ProjectError::LatticeMismatch { field, found, expected } => format!(
            "it was written with {field} of {found}, and this build uses {expected}; \
             loading it would misread every value"
        ),
        ProjectError::TooMuchData { at: Charged::Bodies, bytes, limit } => format!(
            "its bodies and masks come to about {}, past the {:.0} memory ceiling{}",
            Gigabytes::rounded_up(*bytes as f64),
            Gigabytes(*limit as f64),
            what_to_do(None, *bytes, *limit, most)
        ),
        ProjectError::TooMuchData { at: Charged::Section(section), bytes, limit } => format!(
            "with its {} it comes to about {}, past the {:.0} memory ceiling{}",
            section_words(*section),
            Gigabytes::rounded_up(*bytes as f64),
            Gigabytes(*limit as f64),
            what_to_do(Some(*section), *bytes, *limit, most)
        ),
        ProjectError::NodeCount { found, limit } => {
            format!("it claims {found} rows, and a document holds 1 to {limit}")
        }
        ProjectError::TooManyBodies { found, limit } => {
            format!("it claims {found} bodies, and the limit is {limit}")
        }
        ProjectError::ReservedNodeId { found } => {
            format!("it gives a body the reserved id {found}")
        }
        ProjectError::DuplicateNodeId { found } => {
            format!("it gives two rows the same id, {found}")
        }
        ProjectError::ReservedFlags { found } => {
            format!("it sets a reserved flag bit: {found:#018b}")
        }
        ProjectError::UnknownNodeKind(kind) => format!("unknown row kind {kind}"),
        ProjectError::NoBodies => "it holds no bodies at all".into(),
        ProjectError::UnknownBrickTag(tag) => format!("unknown brick kind {tag}"),
        ProjectError::UnknownMaskTag(tag) => format!("unknown mask brick kind {tag}"),
        ProjectError::ReservedMaskFlags { found } => {
            format!("a mask sets a reserved flag bit: {found:#010b}")
        }
        ProjectError::MalformedBrick => "it holds a packed brick that does not unpack".into(),
        ProjectError::NonFiniteValue => "it holds a distance that is not a finite number".into(),
        ProjectError::OutsideTheBand { found } => {
            format!("it holds a distance of {found}, outside the narrow band")
        }
        ProjectError::BrickOutOfRange { found, limit } => {
            format!("it places a brick at {found:?}, and the lattice reaches {limit}")
        }
        ProjectError::UnknownSection { tag } => {
            format!("it holds a section this build does not know, {}", tag_words(tag))
        }
        ProjectError::SectionTwice(section) => {
            format!("it holds its {} twice", section_words(*section))
        }
        ProjectError::SectionOutOfOrder(section) => {
            format!("its {} is out of place", section_words(*section))
        }
        ProjectError::SectionTooLong { section, length, cap } => format!(
            "its {} is {length} bytes, and a file holds at most {cap}",
            section_words(*section)
        ),
        ProjectError::UnreadableSection(section) => {
            format!("its {} cannot be read", section_words(*section))
        }
        ProjectError::Truncated => "the file ends part way through".into(),
        // Taken for what it is, and not said, by who gave it up
        // (`app/saving.rs`).
        ProjectError::GivenUp => "it was given up".into(),
    }
}

/// A section by what it holds.
pub(super) fn section_words(section: Section) -> &'static str {
    match section {
        Section::Paint => "paint",
        Section::Layers => "paint layers",
        Section::References => "reference pictures",
        Section::Combine => "folders' combining",
        Section::Symmetry => "symmetry",
    }
}

/// What a person can do about a document past the memory ceiling, after
/// the sizes, by what took it past (`None` for its bodies): a paint layer
/// can be taken away or merged into another, and the ceiling can be raised
/// in Preferences, which lets the same file through at once (issue 557).
/// Raising it is offered where `most`, what it can be raised to here, holds
/// the `bytes` the document comes to, and where it does not that is said in
/// its place (issue 607), unless it is as high as that already.
fn what_to_do(section: Option<Section>, bytes: u64, limit: u64, most: Option<u64>) -> String {
    let layers = matches!(section, Some(Section::Paint | Section::Layers));
    let (past_any, raise) = match most {
        Some(most) if limit >= most => (String::new(), None),
        Some(most) if bytes > most => {
            (format!(", and past the {:.0} it can be raised to here", Gigabytes(most as f64)), None)
        }
        Some(_) => (String::new(), Some("raise the memory ceiling in Preferences")),
        None => (String::new(), None),
    };
    let what = match (layers, raise) {
        (true, Some(raise)) => format!("; remove or merge paint layers, or {raise}"),
        (true, None) => "; remove or merge paint layers".to_string(),
        (false, Some(raise)) => format!("; {raise}"),
        (false, None) => String::new(),
    };
    past_any + &what
}

/// A tag read from a file: its letters where they are printable, and an
/// escape where not, so that the status line never carries a control byte.
fn tag_words(tag: &[u8; 8]) -> String {
    tag.iter().flat_map(|byte| std::ascii::escape_default(*byte)).map(char::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [`super::words`] on a machine of 32 GB, whatever this one has.
    fn words(error: &ProjectError) -> String {
        words_where(error, Some(32 << 30))
    }

    /// A document that no ceiling this machine can be given would hold is not
    /// told to raise it: to the byte, one that the largest would hold is
    /// (issue 607).
    #[test]
    fn raising_the_ceiling_is_not_offered_past_what_it_can_be_raised_to() {
        let said = |at, bytes| words(&ProjectError::TooMuchData { at, bytes, limit: 6 << 30 });
        let most = 32u64 << 30;
        assert_eq!(
            said(Charged::Bodies, most),
            "its bodies and masks come to about 32.0 GB, past the 6 GB memory ceiling; raise the \
             memory ceiling in Preferences"
        );
        assert_eq!(
            said(Charged::Bodies, most + 1),
            "its bodies and masks come to about 32.1 GB, past the 6 GB memory ceiling, and past \
             the 32 GB it can be raised to here"
        );
        assert_eq!(
            said(Charged::Section(Section::Paint), most + 1),
            "with its paint it comes to about 32.1 GB, past the 6 GB memory ceiling, and past the \
             32 GB it can be raised to here; remove or merge paint layers"
        );
        // Raised as far as it goes already: the one size is said once.
        let highest =
            ProjectError::TooMuchData { at: Charged::Bodies, bytes: most + 1, limit: most };
        assert!(words(&highest).ends_with(", past the 32 GB memory ceiling"));
        let nowhere =
            ProjectError::TooMuchData { at: Charged::Bodies, bytes: most, limit: 4 << 30 };
        assert!(words_where(&nowhere, None).ends_with(" past the 4 GB memory ceiling"));
    }

    /// The sentence the maintainer's ticket asks for, word for word.
    #[test]
    fn an_older_file_says_it_was_made_by_an_older_build() {
        assert_eq!(
            words(&ProjectError::OlderFile { found: 4, wanted: 5 }),
            "made by an older build; this build cannot open it"
        );
    }

    /// A tag is the file's, and may be any eight bytes.
    #[test]
    fn an_unknown_tag_is_named_without_its_control_bytes() {
        let said = words(&ProjectError::UnknownSection { tag: *b"HANI\x00\n\x1bX" });
        assert!(said.ends_with(r"HANI\x00\n\x1bX"), "{said}");
        assert!(!said.chars().any(char::is_control), "{said:?}");
    }

    /// These are a save's refusals as well as an open's, so their words
    /// must be true after "could not write".
    #[test]
    fn a_refusal_a_save_can_give_does_not_speak_of_reading() {
        let said =
            words(&ProjectError::SectionTooLong { section: Section::Symmetry, length: 9, cap: 8 });
        assert!(said.ends_with("a file holds at most 8"), "{said}");
        for at in [Charged::Bodies, Charged::Section(Section::Layers)] {
            let said = words(&ProjectError::TooMuchData { at, bytes: 9 << 30, limit: 6 << 30 });
            assert!(said.contains("past the 6 GB memory ceiling"), "{said}");
        }
    }

    /// A document past the ceiling by its paint is refused by the part
    /// that took it past, so a user knows it is the paint and not the
    /// sculpt (issue 529), in the gigabytes the growth guard quotes the
    /// same ceiling in, and with what to do about it.
    #[test]
    fn a_document_past_the_ceiling_by_its_paint_says_so() {
        let gigabytes = |tenths: u64| tenths * (1 << 30) / 10;
        for (section, named) in [(Section::Paint, "paint"), (Section::Layers, "paint layers")] {
            let said = words(&ProjectError::TooMuchData {
                at: Charged::Section(section),
                bytes: gigabytes(105),
                limit: gigabytes(60),
            });
            assert_eq!(
                said,
                format!(
                    "with its {named} it comes to about 10.5 GB, past the 6 GB memory ceiling; \
                     remove or merge paint layers, or raise the memory ceiling in Preferences"
                )
            );
        }
        let said = words(&ProjectError::TooMuchData {
            at: Charged::Bodies,
            bytes: gigabytes(105),
            limit: gigabytes(60),
        });
        assert_eq!(
            said,
            "its bodies and masks come to about 10.5 GB, past the 6 GB memory ceiling; raise \
             the memory ceiling in Preferences"
        );
    }

    /// What is past the ceiling never reads as the ceiling's own number:
    /// the size is rounded up to the tenth, so one byte over 6 GB is 6.1 GB
    /// (the re-check of pull request 555), and a size that is a whole tenth
    /// is itself.
    #[test]
    fn a_size_just_past_the_ceiling_reads_as_past_it() {
        let six = 6u64 << 30;
        let said = |bytes| {
            words(&ProjectError::TooMuchData {
                at: Charged::Section(Section::Layers),
                bytes,
                limit: six,
            })
        };
        assert_eq!(
            said(six + 1),
            "with its paint layers it comes to about 6.1 GB, past the 6 GB memory ceiling; \
             remove or merge paint layers, or raise the memory ceiling in Preferences"
        );
        assert_eq!(
            said(six + (1 << 29)),
            "with its paint layers it comes to about 6.5 GB, past the 6 GB memory ceiling; \
             remove or merge paint layers, or raise the memory ceiling in Preferences"
        );
    }
}
