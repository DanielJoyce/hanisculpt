// SPDX-License-Identifier: AGPL-3.0-only

//! The slicer and the printer, asked from the Print workspace and the File
//! menu: the sculpt opened in the slicer, how the printer is, and which
//! filaments it has loaded. Their settings are `app/kept_settings.rs`.

use super::*;

/// The sculpt handed to the slicer, and what the printer is asked.
#[derive(Debug, Clone)]
pub enum PrintMessage {
    /// Export the sculpt to a staging file and open it in OrcaSlicer.
    SlicerOpened,
    /// Ask the configured printer what it is doing.
    Checked,
    /// What it said.
    Answered(Result<String, String>),
    /// Ask the printer which filament is loaded, and take it into the palette.
    PaletteSyncRequested,
    /// What it said. `Ok(None)` is a printer that does not report filament,
    /// which is a different thing from one that could not be reached.
    PaletteSynced(Result<Option<Vec<crate::printer::Filament>>, String>),
}

impl Hani {
    /// What a message of the slicer or the printer does.
    pub(super) fn print_changed(&mut self, message: PrintMessage) -> Task<Message> {
        match message {
            PrintMessage::SlicerOpened => {
                self.menu = None;
                self.hand_to_slicer();
            }
            PrintMessage::Checked => {
                self.menu = None;
                let Some(printer) = self.printer_or_said() else {
                    return Task::none();
                };
                self.status = Status::told(format!("asking {}…", printer.host));
                return Task::perform(
                    async move {
                        crate::printer::status(&printer.host, printer.port)
                            .map(|status| status.summary())
                    },
                    |value| Message::Print(PrintMessage::Answered(value)),
                );
            }
            PrintMessage::Answered(answer) => {
                self.status = match answer {
                    Ok(summary) => Status::told(summary),
                    Err(why) => Status::refused(format!("could not reach the printer: {why}")),
                };
            }
            PrintMessage::PaletteSyncRequested => {
                self.menu = None;
                let Some(printer) = self.printer_or_said() else {
                    return Task::none();
                };
                self.status = Status::told(format!("asking {} what is loaded…", printer.host));
                return Task::perform(
                    async move { crate::printer::filaments(&printer.host, printer.port) },
                    |value| Message::Print(PrintMessage::PaletteSynced(value)),
                );
            }
            PrintMessage::PaletteSynced(answer) => {
                self.status = match answer {
                    Ok(Some(reported)) => {
                        let crate::palette::Synced { given, skipped, beyond } =
                            self.palette.sync_from_printer(&reported);
                        // The FILAMENTS fields show what the machine gave,
                        // not what was typed in them and not kept; what it
                        // gave nothing for keeps what was typed (issue 500).
                        for given in &given {
                            self.kept.let_go_of(given);
                        }
                        let loaded = given.len();
                        let plural = |count: usize| if count == 1 { "" } else { "s" };
                        // Saved here rather than on quit: this is the only
                        // moment the palette is known to match the machine, and
                        // a crash between here and quitting would lose the one
                        // thing the user pressed a button to get.
                        let mut said = match self.palette.save(&self.places) {
                            Ok(()) => {
                                Status::told(format!("synced {loaded} filament{}", plural(loaded)))
                            }
                            Err(why) => {
                                let why = crate::files::not_kept("the filaments", why);
                                Status::refused(format!("synced; {why}"))
                            }
                        };
                        // Never a silent partial sync: an empty head is left
                        // alone deliberately, and the user should hear which.
                        if !skipped.is_empty() {
                            let list: Vec<String> = skipped.iter().map(usize::to_string).collect();
                            said = said.and(&format!(
                                ". Slot{} {} empty, left alone",
                                plural(skipped.len()),
                                list.join(", ")
                            ));
                        }
                        if beyond > 0 {
                            said = said.and(&format!(". {beyond} more than there are slots"));
                        }
                        said
                    }
                    Ok(None) => {
                        Status::refused("that printer does not report which filament is loaded")
                    }
                    Err(why) => Status::refused(format!("could not reach the printer: {why}")),
                };
            }
        }
        Task::none()
    }
}
