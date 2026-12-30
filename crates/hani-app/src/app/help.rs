// SPDX-License-Identifier: AGPL-3.0-only

//! Help: what HaniSculpt is, how to get around it, and how it works, as
//! Markdown files drawn in a card.
//!
//! Asked for by the maintainer on 2026-11-26: *"a high level help document
//! describing what this tool is and does and a broad overview of how it
//! works. Question mark button in the top bar before the other window
//! buttons. Help is in markdown files."*
//!
//! The pages are `docs/help/*.md`, compiled in, so they are there in the
//! browser build too and cannot go missing from an install. A page links to
//! another as `help:<name>`; a link to anything else goes through the one
//! guard every link does (`links.rs`). Parsed when Help opens, not at start.
//!
//! Opened by the `?` in the title bar, before the window buttons, and by the
//! Help menu, and by the keyboard's `?`; closed by its own button or Escape.
//! The card of keys is in the Help menu (issue 269).
//!
//! The pages are tabs across the top, each with a line on hover saying what
//! it covers, and a search box finds the sections of every page that say
//! what was typed: the maintainer's second ask of the same day, *"have the
//! help browser use tabs and search to navigate between things. Also
//! tooltips for sections"*. The sections of the panel take a hover line
//! from here too ([`section_tip`]), so that the help and the panel say the
//! same thing of each.

use iced::widget::{button, column, container, markdown, row, scrollable, space, text, text_input};
use iced::{Alignment, Element, Length, Task};

use super::Hani;
use crate::message::{HelpMessage, Message, PanelSection};
use crate::theme;

/// The pages, in the order of their tabs: the name a link uses, the tab's
/// title, the line its tab shows on hover, and the Markdown.
const PAGES: [(&str, &str, &str, &str); 5] = [
    (
        "what-it-is",
        "What it is",
        "What HaniSculpt is for and what it can do",
        include_str!("../../../../docs/help/what-it-is.md"),
    ),
    (
        "getting-around",
        "Getting around",
        "The workspaces, the window, the view, the keys and the bodies",
        include_str!("../../../../docs/help/getting-around.md"),
    ),
    (
        "how-it-works",
        "How it works",
        "The field, the brushes, the mesh, the paint and the files, in broad terms",
        include_str!("../../../../docs/help/how-it-works.md"),
    ),
    (
        "paints",
        "Paints",
        "The kinds of paint and what each does, varnish, and flattening layers",
        include_str!("../../../../docs/help/paints.md"),
    ),
    (
        "lighting",
        "Lighting",
        "The presets, a light with the camera or fixed, and the unpainted materials",
        include_str!("../../../../docs/help/lighting.md"),
    ),
];

/// The most search results shown.
const MOST_FOUND: usize = 12;

/// What a link to another page starts with.
const PAGE_LINK: &str = "help:";

/// Help, open or not, and the page shown.
#[derive(Debug, Default)]
pub(super) struct HelpState {
    pub open: bool,
    pub page: usize,
    /// What is typed in the search box. Empty shows the page.
    pub query: String,
    /// Each page parsed, once Help has been opened.
    pages: Vec<markdown::Content>,
}

/// One section of one page that says what was searched for: the page, the
/// section's heading, and the line that says it.
#[derive(Debug, Clone, PartialEq)]
struct Found {
    page: usize,
    heading: String,
    line: String,
}

/// The sections of every page that contain every word of `query`, ignoring
/// case: by heading and by line, the heading first.
fn search(query: &str) -> Vec<Found> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    for (page, (_, title, _, source)) in PAGES.iter().enumerate() {
        let text = body(source);
        let mut heading = title.to_string();
        let mut section = String::new();
        let finish = |heading: &str, section: &str, found: &mut Vec<Found>| {
            let lower = format!("{heading}\n{section}").to_lowercase();
            if words.iter().all(|word| lower.contains(word.as_str())) {
                let line = section
                    .lines()
                    .find(|line| {
                        words.iter().any(|word| line.to_lowercase().contains(word.as_str()))
                    })
                    .unwrap_or_default()
                    .trim()
                    .trim_start_matches("- ")
                    .replace("**", "")
                    .replace('*', "");
                found.push(Found { page, heading: heading.to_string(), line });
            }
        };
        for line in text.lines() {
            if let Some(next) = line.strip_prefix("## ").or_else(|| line.strip_prefix("# ")) {
                finish(&heading, &section, &mut found);
                heading = next.trim().to_string();
                section.clear();
            } else {
                section.push_str(line);
                section.push('\n');
            }
        }
        finish(&heading, &section, &mut found);
    }
    found.retain(|each| !each.line.is_empty() || !each.heading.is_empty());
    found.truncate(MOST_FOUND);
    found
}

/// A page's Markdown without the licence comment each file opens with.
fn body(source: &str) -> String {
    source
        .lines()
        .filter(|line| !line.trim_start().starts_with("<!--"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The page a `help:` link names.
fn page_named(link: &str) -> Option<usize> {
    let name = link.strip_prefix(PAGE_LINK)?;
    PAGES.iter().position(|(slug, _, _, _)| *slug == name)
}

impl Hani {
    pub(super) fn help_changed(&mut self, message: HelpMessage) -> Task<Message> {
        match message {
            HelpMessage::Opened => {
                self.top_menu = None;
                if self.help.pages.is_empty() {
                    self.help.pages = PAGES
                        .iter()
                        .map(|(_, _, _, source)| markdown::Content::parse(&body(source)))
                        .collect();
                }
                self.help.open = true;
            }
            HelpMessage::Page(page) => {
                self.help.page = page.min(PAGES.len() - 1);
                // A page chosen, from a tab or a result, is what is shown.
                self.help.query.clear();
            }
            HelpMessage::Searched(query) => self.help.query = query,
            HelpMessage::Link(link) => match page_named(&link) {
                Some(page) => self.help.page = page,
                None => return self.open_link(&link),
            },
            HelpMessage::Closed => self.help.open = false,
        }
        Task::none()
    }

    /// Open `link` in the browser, and say so if nothing does. See
    /// `links.rs`.
    pub(super) fn open_link(&mut self, link: &str) -> Task<Message> {
        self.open_link_saying(link, |why| why)
    }

    /// [`Self::open_link`], where more is to be said than that.
    pub(super) fn open_link_saying(
        &mut self,
        link: &str,
        unopened: fn(String) -> String,
    ) -> Task<Message> {
        match crate::links::open_in_browser(link) {
            Ok(task) => task.map(move |why| Message::LinkUnopened(unopened(why))),
            Err(why) => {
                self.status = unopened(why);
                Task::none()
            }
        }
    }

    /// Escape: close Help, and say whether it was open.
    pub(super) fn help_escaped(&mut self) -> bool {
        std::mem::replace(&mut self.help.open, false)
    }

    /// The `?` in the title bar.
    pub(super) fn help_button(&self) -> Element<'_, Message> {
        crate::ui::tip(
            button(text("?").size(theme::TEXT_SIZE).color(theme::TEXT_DIM))
                .padding(iced::Padding { top: theme::S1, bottom: theme::S1, left: 9.0, right: 9.0 })
                .style(theme::window_control)
                .on_press(Message::Help(HelpMessage::Opened)),
            "Help",
        )
    }

    /// The card, over everything below it.
    pub(super) fn help_card(&self) -> Element<'_, Message> {
        let searching = !self.help.query.trim().is_empty();
        let tabs = PAGES.iter().enumerate().fold(
            row![].spacing(theme::S1).width(Length::Fill),
            |tabs, (index, (_, title, tip, _))| {
                tabs.push(crate::ui::tip(
                    crate::ui::toggle(
                        *title,
                        index == self.help.page && !searching,
                        Message::Help(HelpMessage::Page(index)),
                    ),
                    *tip,
                ))
            },
        );
        let page: Element<'_, Message> =
            if searching { self.help_results() } else { self.help_page() };
        let card = container(
            column![
                row![
                    // The mark, the simple icon, as the maintainer asked on
                    // 2026-11-27; the lockup is About's. See `app/about.rs`.
                    crate::logo::mark(32.0),
                    text("Help").size(theme::TITLE_SIZE).color(theme::TEXT),
                    space().width(Length::Fill),
                    text_input("Search help", &self.help.query)
                        .on_input(|query| Message::Help(HelpMessage::Searched(query)))
                        .size(theme::LABEL_SIZE)
                        .padding(theme::S2)
                        .width(Length::Fixed(260.0)),
                    crate::ui::close_button(Message::Help(HelpMessage::Closed)),
                ]
                .spacing(theme::S3)
                .align_y(Alignment::Center),
                tabs,
                scrollable(
                    container(page)
                        .padding(iced::Padding { right: theme::S4, ..iced::Padding::ZERO })
                )
                .height(Length::Fill)
                .width(Length::Fill),
            ]
            .spacing(theme::S4),
        )
        .padding(theme::S5)
        .max_width(980.0)
        .max_height(720.0)
        .style(theme::menu_card);
        super::panel::modal_layer(card)
    }

    /// What the search found: a row a section, which opens its page.
    fn help_results(&self) -> Element<'_, Message> {
        let found = search(&self.help.query);
        if found.is_empty() {
            return text("Nothing found").size(theme::LABEL_SIZE).color(theme::TEXT_MUTE).into();
        }
        found
            .into_iter()
            .fold(column![].spacing(theme::S2), |list, each| {
                let title = PAGES[each.page].1;
                list.push(crate::ui::tip(
                    button(
                        column![
                            text(format!("{title}: {}", each.heading))
                                .size(theme::LABEL_SIZE)
                                .color(theme::TEXT),
                            text(each.line).size(theme::CAPTION_SIZE).color(theme::TEXT_DIM),
                        ]
                        .spacing(2),
                    )
                    .width(Length::Fill)
                    .padding(theme::S2)
                    .style(theme::tool_button)
                    .on_press(Message::Help(HelpMessage::Page(each.page))),
                    "Open the page this was found on",
                ))
            })
            .into()
    }

    /// The page in hand, drawn.
    fn help_page(&self) -> Element<'_, Message> {
        match self.help.pages.get(self.help.page) {
            Some(content) => markdown::view(
                content.items(),
                markdown::Settings::with_text_size(
                    theme::TEXT_SIZE,
                    markdown::Style {
                        // The application's own faces, which in a browser
                        // are the only ones there are: a span asked for in a
                        // family or a style with no face panics there. Bold
                        // and italic spans keep this family. See
                        // `theme::MONO` and `assets/fonts`.
                        font: theme::FONT,
                        inline_code_font: theme::MONO,
                        code_block_font: theme::MONO,
                        ..markdown::Style::from_palette(theme::theme().palette())
                    },
                ),
            )
            .map(|link| Message::Help(HelpMessage::Link(link))),
            None => space().into(),
        }
    }
}

/// What a block of the dock is for, shown when the pointer rests on its
/// heading. A few words each, as the names of the icon buttons are.
pub(super) fn section_tip(which: PanelSection) -> &'static str {
    match which {
        PanelSection::Bodies => "Every body in the document: pick, hide, group and arrange them",
        PanelSection::Workbench => "Try a brush on a ball or a copy, away from the model",
        PanelSection::Place => "The part in hand: keep or revert its changes, and how it goes on",
        PanelSection::Models => "The models of the brush in hand, to set down one of",
        PanelSection::Size => "How big the tool in hand is, and how strongly it works",
        PanelSection::Falloff => "How the tool's edge falls away from its middle",
        PanelSection::Effect => "What the brush does to the surface, amount by amount",
        PanelSection::Tip => "A picture across the tip: where it is bright the brush works",
        PanelSection::Stroke => "How a stroke is laid down",
        PanelSection::Reshape => "Thicken, thin or sharpen the whole body; twist, bend or taper it",
        PanelSection::HollowAndExtract => {
            "Hollow the body to a wall, or the masked area as a plate of its own"
        }
        PanelSection::Symmetry => "Every stroke mirrored across planes and copied round an axis",
        PanelSection::Revolve => "Draw a line beside an axis and spin it into a new body",
        PanelSection::References => "Pictures to model against, and a floor, kept in the file",
        PanelSection::Pattern => "A texture pressed in by whatever brush is in hand",
        PanelSection::Resolution => "How fine the voxels are, and what that costs",
        PanelSection::Filament => "The filaments loaded in the printer, for a 3MF in colour",
        PanelSection::Lighting => "The lights on the model",
        PanelSection::Structure => {
            "Add, delete, copy, merge, split and group bodies, and show them all"
        }
        PanelSection::Combine => "Add, cut or keep the body with the one below it",
        PanelSection::SizeAndFacing => "How big the model prints, and which way it faces",
        PanelSection::UnpaintedMaterial => "What a body with no paint on it is made of",
        PanelSection::Display => "What the view draws: paint, creases, overhangs, the mask",
        PanelSection::Layers => {
            "The paint layers: where a stroke goes, how each blends, and its metal"
        }
        PanelSection::Film => "How films pool in recesses, and how big metal flakes are",
        PanelSection::Coats => "Whole coats in one press: base coat, zenithal, sponging",
        PanelSection::Varnish => "A varnish over the whole body, and the finish it lays",
        PanelSection::Joins => "How softly each row of the folder joins the rows above it",
        PanelSection::SculptBrushes => "The brushes that push, pull and smooth the surface",
        PanelSection::LinesAndStamps => "Brushes that draw a line or press a stamp",
        PanelSection::AddBakedIn => "Shapes and cables set down by a drag, joined into the body",
        PanelSection::Yours => "The brushes you have kept",
        PanelSection::ShapesAndCables => "Shapes and cables set down by a drag, a body each",
        PanelSection::BodyCopies => "A body of the document, set down again as a new one",
        PanelSection::Maps => "A picture whose brightness is height, pressed into the surface",
        PanelSection::Rack => "The paints in hand to choose from, and the index to add more",
        PanelSection::PaintInHand => "What the brush does, and the colour it lays",
        PanelSection::Touch => "How the brush touches the surface, and that touch's settings",
        PanelSection::Files => "How fine the mesh is, and a file in each format",
        PanelSection::WithThePaint => "Files that carry the paint as a picture",
        PanelSection::Mask => "Clear, invert, blur, grow and make the mask, and split it off",
        PanelSection::Part => "Ring or line, and what is done with the ring proposed",
        PanelSection::PartingKey => "The keys Part makes, and a plate to try their fit",
        PanelSection::Check => "The faces that lean too far to print without support, on the model",
        PanelSection::SlicerAndPrinter => {
            "The printer's address and the slicer's folder; ask the printer, open the slicer"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> Hani {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        app.welcome = false;
        app
    }

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    #[test]
    fn every_page_has_a_title_and_something_on_it() {
        for (slug, title, _, source) in PAGES {
            let content = markdown::Content::parse(&body(source));
            assert!(content.items().len() > 3, "{slug} is nearly empty");
            assert!(!title.is_empty());
            assert!(!body(source).contains("SPDX"), "{slug} shows its licence comment");
        }
    }

    #[test]
    fn every_page_link_names_a_page() {
        for (slug, _, _, source) in PAGES {
            for (at, _) in source.match_indices("(help:") {
                let name: String = source[at + 1..].chars().take_while(|c| *c != ')').collect();
                assert!(page_named(&name).is_some(), "{slug} links to {name}, which is no page");
            }
            // And a link out of the help is one the application opens.
            for (at, _) in source.match_indices("(https:") {
                let link: String = source[at + 1..].chars().take_while(|c| *c != ')').collect();
                assert!(crate::links::may_be_opened(&link), "{slug} links to {link}, refused");
            }
        }
    }

    #[test]
    fn help_opens_turns_pages_follows_links_and_closes() {
        let mut app = app();
        update(&mut app, Message::Help(HelpMessage::Opened));
        assert!(app.help.open);
        assert_eq!(app.help.pages.len(), PAGES.len());
        drop(app.help_card());
        drop(app.help_button());
        update(&mut app, Message::Help(HelpMessage::Page(2)));
        assert_eq!(app.help.page, 2);
        update(&mut app, Message::Help(HelpMessage::Link("help:getting-around".into())));
        assert_eq!(app.help.page, 1);
        update(&mut app, Message::Help(HelpMessage::Link("https://example.test/".into())));
        assert_eq!(app.help.page, 1, "a link off the help leaves the page as it was");
        assert!(app.help_escaped());
        assert!(!app.help.open);
        assert!(!app.help_escaped(), "a second escape has nothing to close");
    }

    #[test]
    fn search_finds_sections_by_every_word_and_a_result_opens_its_page() {
        let found = search("wash recesses");
        assert!(!found.is_empty(), "nothing found for a wash");
        assert!(found.iter().all(|each| {
            let line = each.line.to_lowercase();
            line.contains("wash") || line.contains("recess")
        }));
        assert!(search("").is_empty());
        assert!(search("zzzz nowhere").is_empty());
        let mut app = app();
        update(&mut app, Message::Help(HelpMessage::Opened));
        update(&mut app, Message::Help(HelpMessage::Searched("voxels".into())));
        drop(app.help_card());
        let page = search("voxels")[0].page;
        update(&mut app, Message::Help(HelpMessage::Page(page)));
        assert_eq!(app.help.page, page);
        assert!(app.help.query.is_empty(), "choosing a result shows its page");
    }

    #[test]
    fn every_section_of_the_panel_has_a_tip() {
        for which in PanelSection::ALL {
            assert!(!section_tip(which).is_empty(), "{which:?}");
        }
    }
}
