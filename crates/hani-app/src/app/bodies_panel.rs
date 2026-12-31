// SPDX-License-Identifier: AGPL-3.0-only

//! BODIES: the list of bodies and folders and what is pressed on it, and the
//! cards that ask before bodies are deleted, merged or split. What a press does
//! is `app/outliner.rs`.

use iced::widget::{
    button, column, container, mouse_area, row, scrollable, space, text, text_input,
};
use iced::{Alignment, Element, Length, Padding};

use super::Hani;
use super::cards::{answer_button, modal_layer};
use crate::app::{OutlinerMessage, PanelSection};
use crate::icon;
use crate::message::Message;
use crate::theme;
use crate::viewport::ThumbnailCell;

/// Everything one body row draws that is not a field of its own `Node`.
///
/// **A struct, because every one of these is worked out ONCE for the whole
/// list.** Each is a subtree question -- how many bodies are under this row,
/// whether the active body is, whether solo is showing it -- and asked per row
/// each would be a walk per row: `O(n^2)` at display rate, which is the mistake
/// this panel's header exists to forbid. Bundled rather than passed as five
/// positional `bool`s, because five bare booleans at a call site is exactly the
/// shape that gets two of them swapped.
#[derive(Debug, Clone, Copy)]
struct RowFacts {
    /// Bodies in this row's subtree. Zero for a body, which counts nothing but
    /// itself.
    count: usize,
    /// Draw the accent bar: this row is active, or it is a COLLAPSED folder
    /// holding the active body, whose own row is therefore not on screen.
    marked: bool,
    /// Offer the solo circle: this row is active, or it is a folder holding the
    /// active body, collapsed or not.
    soloable: bool,
    /// This row is the one solo is showing, so its circle is the way out.
    soloed: bool,
    /// Solo is off, or this row is inside the soloed subtree. `false` is the
    /// fourth eye state: the row's own eye is on and it is still not drawn.
    in_scope: bool,
    /// A row drag is in flight, so every row tracks the pointer and the one
    /// under it decides where the block would go.
    ///
    /// List-wide rather than per row, as `refusing` below it is, and here
    /// anyway: the alternative is more positional arguments on `body_row`,
    /// which is the shape this struct exists to avoid.
    dragging: bool,
    /// ...and the gap the pointer is over refuses the block, so the cursor says
    /// so. There is no indicator in this state, which is exactly why the cursor
    /// has to carry it. A press that has not moved yet is NOT this: nothing has
    /// been refused, the drag simply has not started.
    refusing: bool,
    /// This row is the dragged block's root, folded away for the duration.
    ///
    /// Otherwise an expanded twelve-child folder makes twelve rows dead with no
    /// local feedback while the explanation appears in a status line at the
    /// other end of the window. **It is a drawing state and not a document
    /// edit**: the `collapsed` bit is in the file, and a drag that dirtied it
    /// would cost an undo press for a gesture that moved nothing.
    folded: bool,
    /// The drop would land INSIDE this row: it is a closed folder and the
    /// pointer is in its middle band.
    drop_into: bool,
}

/// One row of the body list, and how tall it is laid out.
///
/// **Fixed rather than left to the content**, and that is load-bearing rather
/// than tidy: which band of a row the pointer is in is a fraction of the row's
/// height, `mouse_area::on_move` reports a point and not a fraction, and the
/// only height the panel can divide by is one it chose. It is also the number
/// the scrollable is already sized in, so the six-rows-visible promise stops
/// being approximate.
const ROW_H: f32 = 32.0;

const ROW_H_BARE: f32 = 22.0;

/// How far one level of nesting indents a row, and the width of the accent bar
/// down its inside edge.
///
/// At module scope because the drop indicator is drawn at the same indent as
/// the row it would become a sibling of, and it is not a row.
const INDENT_PER_DEPTH: f32 = 12.0;

const MARKER: f32 = 2.0;

impl Hani {
    /// `SOLO: <name>  [exit]`, drawn beside the Bodies heading while the mode is
    /// on.
    ///
    /// **Persistent, and outside the scrollable.** Without it, soloing a body
    /// deep in a twenty-node tree and scrolling away leaves one body on screen,
    /// nineteen missing, and no indicator anywhere: every eye in view still
    /// reads "visible", because solo is a mask over those bits and never a write
    /// to them. The MESH POOL FULL banner is the existing pattern for a mode the
    /// viewport cannot explain by itself, and this doubles as the exit.
    ///
    /// Nothing here is computed or formatted: the name is borrowed straight out
    /// of the document, and the whole badge is skipped by an `Option` when solo
    /// is off.
    pub(super) fn solo_badge(&self, which: PanelSection) -> Option<Element<'_, Message>> {
        if which != PanelSection::Bodies {
            return None;
        }
        let node = self.doc.node(self.solo?)?;
        Some(
            row![
                text("SOLO").size(theme::CAPTION_SIZE).color(theme::ACCENT),
                text(node.name.as_str()).size(theme::CAPTION_SIZE).color(theme::TEXT_DIM),
                crate::ui::icon_button(icon::IconName::Close, "Leave solo")
                    .drawing(crate::ui::Drawing::Inline)
                    .fitted(theme::PAD_FIELD)
                    .quiet()
                    .on_press(Message::Outliner(OutlinerMessage::SoloExited)),
            ]
            .align_y(Alignment::Center)
            .spacing(theme::S1)
            .into(),
        )
    }

    /// Every body in the sculpt, the verbs that act on one, and the switch that
    /// turns the pictures off.
    ///
    /// # Nothing in a row may compute anything
    ///
    /// `view()` runs at display rate off `window::frames()`, so a row that
    /// formats a triangle count, measures a bound or diffs staleness repeats the
    /// mistake `detail_advice` is cached to avoid, multiplied by the number of
    /// bodies. Every value a row reads here is either already in a field
    /// (`shown`, `active`) or is a borrowed `&str`; nothing allocates a string
    /// and nothing walks a brick map.
    ///
    /// # A plain `column`, deliberately not a `keyed_column`
    ///
    /// `keyed::Column::draw` iterates every child with no viewport test
    /// (`iced_widget-0.14.2/src/keyed/column.rs:355-364`) where plain
    /// `Column::draw` filters on `layout.bounds().intersects(viewport)`
    /// (`column.rs:328`), and a `scrollable` passes its translated visible
    /// bounds down as that viewport. At 128 rows the keyed one pushes 128
    /// heap-boxed primitives every frame to show six. The widget state it exists
    /// to preserve does not survive the case it would be chosen for either: its
    /// diff splices on a length change and otherwise zips by index
    /// (`keyed/column.rs:228-244`), so state does not follow a row moved by a
    /// same-length reorder.
    ///
    /// # Walked tree-shaped, and every per-row number worked out ONCE
    ///
    /// The two things a folder row has to show that a body row does not -- how
    /// many bodies are inside it, and whether the active body is one of them --
    /// are both subtree questions, and asked per row they would each be a walk
    /// per row: `O(n^2)` at display rate. Both are answered here in one pass
    /// apiece, before a single row is built. Nothing in a row computes
    /// anything.
    ///
    /// The counts need one `Vec` a frame, which is the deliberate trade: one
    /// small allocation for the whole list beats one per row, and this function
    /// is already building an `Element` per visible row.
    pub(super) fn bodies_panel(&self) -> Element<'_, Message> {
        /// Six rows with pictures, eight without: the same 190-odd pixels
        /// either way, so turning the pictures off buys rows rather than space.
        const VISIBLE_ROWS: f32 = 6.0;
        const VISIBLE_ROWS_BARE: f32 = 8.0;

        // Bodies per folder subtree, by node position. One backward pass with a
        // fixed accumulator; see `Document::subtree_body_counts`.
        let mut counts = Vec::new();
        self.doc.subtree_body_counts(&mut counts);
        // Which folders have the active body somewhere beneath them. A forward
        // pass over the ancestor chain, which is the same shape
        // `resolve_visibility` uses and for the same reason: preorder means the
        // chain is a fixed-size array and never a search.
        let holds_active = self.folders_holding_the_active_body();
        // The rows solo is showing, as ONE range. A subtree is a contiguous
        // preorder run, so the scope test per row is an integer comparison --
        // the same property that makes the resolver's own solo test one
        // comparison, and the reason no row has to ask the document anything.
        let scope = self.solo.and_then(|id| self.doc.subtree_of(id));
        // The row being dragged, if one is, resolved ONCE for the whole list --
        // one scan of at most `MAX_NODES` rows, the same shape as the two passes
        // above and for the same reason. Everything else about the drag was
        // worked out in `update`; see `RowDrag`.
        //
        // `folding` is only the row that is really being DRAGGED, which is not
        // the same as the row that was pressed: a press is not a drag until the
        // pointer moves, and folding on the press alone would snap a folder
        // shut on every plain click on its row.
        let folding = self
            .row_drag
            .filter(|drag| drag.under_way())
            .and_then(|drag| self.doc.index_of(drag.id));
        let (target, into, refusing) = match self.row_drag {
            Some(drag) => (drag.target, drag.into, drag.said.is_some()),
            None => (None, None, false),
        };

        let mut rows = column![].spacing(1);
        // The depth below which rows belong to a collapsed subtree and are not
        // drawn. A collapsed folder changes only what is DRAWN -- never what a
        // command does -- which is the ZBrush failure this design is written
        // against.
        let mut skip_below: Option<u8> = None;
        // Whether the drop line has been placed yet. It goes in front of the
        // first DRAWN row at or after the insertion index, which is not the
        // same as the row at that index: the gap may be behind a folded
        // subtree, and the line still has to appear somewhere the eye can see
        // it.
        let mut line_placed = false;
        for (index, node) in self.doc.nodes().iter().enumerate() {
            if let Some(depth) = skip_below {
                if node.depth() > depth {
                    continue;
                }
                skip_below = None;
            }
            let folded = folding == Some(index);
            if node.collapsed || folded {
                skip_below = Some(node.depth());
            }
            // The line, in front of the first drawn row at or after the gap.
            // One integer comparison per row, which is all a row may cost.
            if let Some(target) = target
                && into.is_none()
                && !line_placed
                && index >= target.at
            {
                rows = rows.push(drop_line(target.depth));
                line_placed = true;
            }
            let holds = holds_active.get(index).copied().unwrap_or(false);
            let facts = RowFacts {
                count: counts.get(index).copied().unwrap_or(0),
                marked: node.id == self.doc.active()
                    || (node.collapsed && holds)
                    // A folder under the gizmo. See `app/group_gizmo.rs`.
                    || self.gizmo.is_some_and(|gizmo| gizmo.body == node.id),
                // The active row, or any folder holding it -- collapsed or not,
                // which is where this parts company with `marked`. Solo is
                // enterable from nowhere else, and that is what keeps "the
                // active body is displayed-visible" true on the way IN with no
                // extra machinery: a click on another row selects it first.
                soloable: node.id == self.doc.active() || holds,
                soloed: self.solo == Some(node.id),
                in_scope: scope.as_ref().is_none_or(|range| range.contains(&index)),
                dragging: self.row_drag.is_some(),
                refusing,
                folded,
                drop_into: into == Some(index),
            };
            rows = rows.push(self.body_row(index, node, facts));
        }
        // A gap past the last drawn row: the block goes to the very bottom.
        if let Some(target) = target
            && into.is_none()
            && !line_placed
        {
            rows = rows.push(drop_line(target.depth));
        }

        let row_h = self.row_height();
        let visible_rows = if self.thumbnails { VISIBLE_ROWS } else { VISIBLE_ROWS_BARE };

        // Explode and Solo active are on the heading, so that they are there
        // with BODIES shut: `Hani::bodies_block`. The pictures' switch is in
        // the View menu and on the Scene tab's DISPLAY. Choosing a body, its
        // eye and solo work in every mode; adding, deleting, duplicating,
        // merging, splitting and combining bodies are the Model tab's
        // STRUCTURE and COMBINE (`app/model_tab.rs`, issue 270).
        scrollable(rows).height(Length::Fixed(row_h * visible_rows)).into()
    }

    /// STRUCTURE's verbs on the active body: add one, delete, duplicate,
    /// merge down and split, as BODIES' foot had them until issue 270's
    /// piece 2. See `app/model_tab.rs`.
    pub(super) fn body_verbs(&self) -> Element<'_, Message> {
        row![
            crate::ui::icon_button(icon::IconName::Plus, "Add a body")
                .drawing(crate::ui::Drawing::Inline)
                .fitted(theme::PAD_BUTTON)
                .lit(self.adding)
                .on_press(Message::Outliner(OutlinerMessage::PrimitiveMenuToggled)),
            // Greyed rather than refusing on press: the last body cannot go,
            // and a button that looks pressable and is not teaches the user
            // that the application ignores them.
            crate::ui::icon_button(icon::IconName::Trash, "Delete this body")
                .drawing(crate::ui::Drawing::Inline)
                .fitted(theme::PAD_BUTTON)
                .on_press_maybe(
                    (self.doc.body_count() > 1)
                        .then_some(Message::Outliner(OutlinerMessage::Deleted))
                ),
            // Always pressable, and REFUSING on press with the count in the
            // status line -- never greyed. Three reasons, in order of weight:
            //
            // * it is what the plan asks for by name, and what `+` beside it
            //   already does. All four of duplicate's refusals then read the
            //   same way, where greying could only ever cover two of them: the
            //   memory and mesh-pool ceilings CANNOT be greyed for, because
            //   reading them costs a walk of a brick map and a lock on the pool
            //   stats and this row is built every frame;
            // * greying here would be INVISIBLE. `theme::tool_button` returns
            //   `PANEL_2` for `Status::Disabled` exactly as it does for
            //   `Status::Active`, and the icon's colour is passed in at this
            //   call site independently of button status, so iced would draw a
            //   dead button identical to a live one. A button that looks
            //   pressable and does nothing AND says nothing is the worst of the
            //   three options, not the safe one;
            // * a greyed button says only "no". The refusal says which ceiling
            //   and how far over it, which is the only form in which any of
            //   this is useful to someone with sixty-four bodies open.
            crate::ui::icon_button(icon::IconName::Copy, "Duplicate")
                .drawing(crate::ui::Drawing::Inline)
                .fitted(theme::PAD_BUTTON)
                .on_press(Message::Outliner(OutlinerMessage::Duplicated)),
            // Always pressable and refusing on press, for the three reasons
            // above -- and here the first of them is sharper still. Whether a
            // merge is legal is "is the next row a body at this depth", which
            // is cheap; whether it needs asking first is a walk of the source's
            // brick map, which is not, and this row is built every frame. Two
            // of merge's outcomes could be greyed for and the third could not,
            // so all three refuse the same way and each says which it is.
            crate::ui::icon_button(icon::IconName::MergeDown, "Merge into the body below")
                .drawing(crate::ui::Drawing::Inline)
                .fitted(theme::PAD_BUTTON)
                .on_press(Message::Outliner(OutlinerMessage::MergedDown)),
            // Always pressable and refusing on press, for the same three
            // reasons. Whether a split would do anything cannot be known
            // without walking every voxel of the body, which is the one thing
            // a row built every frame may never do -- so there is nothing to
            // grey on, and the answer arrives as a card or as a status line.
            crate::ui::icon_button(icon::IconName::Split, "Split into its separate pieces")
                .drawing(crate::ui::Drawing::Inline)
                .fitted(theme::PAD_BUTTON)
                .on_press(Message::Outliner(OutlinerMessage::Split)),
        ]
        .spacing(theme::S2)
        .into()
    }

    /// The shapes `+` offers while its menu is open.
    pub(super) fn primitive_choices(&self) -> Element<'_, Message> {
        // As TEXT and not icons. Three glyphs that are not drawn, and a cube
        // at 11 px is a smudge -- the words are shorter to read than the
        // pictures would be to learn.
        hani_core::PrimitiveKind::ALL
            .into_iter()
            .fold(row![].spacing(theme::S1), |assembled, kind| {
                assembled.push(
                    button(text(kind.label()).size(theme::LABEL_SIZE))
                        .width(Length::Fill)
                        .style(theme::tool_button)
                        .on_press(Message::Outliner(OutlinerMessage::PrimitiveAdded(kind))),
                )
            })
            .into()
    }

    /// One row of the body list, body or folder.
    ///
    /// A body: `[marker][indent][disclosure spacer][thumbnail][name, Fill][eye]`.
    /// A folder: `[marker][indent][chevron][name, Fill][count][trash][eye]`.
    ///
    /// `count` and `marked` are worked out ONCE for the whole list by
    /// [`Hani::bodies_panel`], never here: both are subtree questions, and a
    /// subtree walk per row is `O(n^2)` at display rate. So is every other field
    /// of [`RowFacts`], for the same reason.
    ///
    /// # Clicking the eye must never change the active body, and it costs no
    /// code at all
    ///
    /// `MouseArea::update` (`iced_widget-0.14.2/src/mouse_area.rs:219-244`)
    /// forwards to its content first and then returns early on
    /// `shell.is_event_captured()`, and `Button` captures `ButtonPressed` when
    /// it has an `on_press` and the cursor is over it. So the eye's button eats
    /// the press and the row's `mouse_area` never sees it. **Do not "tidy" this
    /// into a row of buttons or an `on_press` on the eye's parent** -- this is
    /// Photoshop's quiet load-bearing property, the one that lets you audit
    /// visibility across twelve bodies without losing the body you were
    /// sculpting. The chevron and the folder's trash ride on the same
    /// mechanism, which is why neither needs to know the row exists.
    ///
    /// The thumbnail is INERT for the same mechanism read the other way: it is a
    /// styled `container`, which captures nothing, so the row press passes
    /// through it. It must not become a `Button` -- it is the largest target in
    /// the row, and Photoshop puts a different action on a ctrl-clicked layer
    /// thumbnail that users hit constantly.
    ///
    /// # Every row's eye means the same thing, including the active row's
    ///
    /// ZBrush's does not: clicking the selected row's eye there hides
    /// everything, and a click a few pixels lower hides just that one. That is
    /// documented behaviour and exactly the presentation this brief exists to
    /// escape.
    ///
    /// # Four eye states, two signals each
    ///
    /// `ICON_INLINE` is 11 px, where an eye with a hairline through it is a
    /// dot, so the glyph never carries a state on its own:
    ///
    /// | state | glyph | name |
    /// |---|---|---|
    /// | shown | `Eye` in `TEXT` | `TEXT` |
    /// | hidden by itself | `EyeOff` in `TEXT_MUTE` | `TEXT_MUTE` |
    /// | hidden by an ancestor folder | `Eye` in `TEXT_MUTE` | `TEXT_MUTE` |
    /// | out of the solo scope | `Eye` in `TEXT_MUTE`, row background dimmed | `TEXT_MUTE` |
    ///
    /// The last two fall out of the first two rather than being written: the
    /// glyph reads this row's OWN eye and the colour reads the RESOLVED answer,
    /// so a row whose own eye is on inside a hidden folder, or outside the solo
    /// scope, shows a bright-shaped eye in a muted colour. That is Photoshop's
    /// grey eye, and it is what says "your bit is still on; something above you
    /// is not". The fourth adds the recessed background, because it is the one
    /// state where the eye is also REFUSED, and a control that will not do what
    /// it looks like needs more than a shade of grey to say so.
    fn body_row<'a>(
        &'a self,
        index: usize,
        node: &'a hani_core::Node,
        facts: RowFacts,
    ) -> Element<'a, Message> {
        const THUMBNAIL: f32 = 28.0;
        /// The folder chevron's column. A body row spends it on empty space so
        /// that the two line up.
        const DISCLOSURE: f32 = 11.0;

        let active = node.id == self.doc.active();
        // Already resolved, once, by `publish_visibility`. A row must never
        // resolve it for itself: that is the walk that makes twelve rows twelve
        // walks, every frame.
        let drawn = self.shown.get(index).copied().unwrap_or(true);
        let ink = if drawn { theme::TEXT } else { theme::TEXT_MUTE };

        let eye = if node.visible { icon::IconName::Eye } else { icon::IconName::EyeOff };
        let eye_ink = if drawn { theme::TEXT } else { theme::TEXT_MUTE };

        let mut line = row![
            // **The marker is `marked` and not `active`**, and the difference
            // is the whole point of it on a folder: a collapsed folder holding
            // the active body draws the bar, because the row that would
            // otherwise carry it is not on screen. Without that, selecting a
            // body inside a folder and closing it leaves nothing anywhere
            // saying where the brush will land.
            container(space())
                .width(Length::Fixed(MARKER))
                .height(Length::Fill)
                .style(if facts.marked { theme::body_row_marker } else { theme::body_row },),
            // Everything before this point, plus the spacing either side of it,
            // is what [`row_content_x`] reproduces for the drop line. Changing
            // the marker, this indent or the spacing below moves the line too,
            // and `the_drop_line_starts_where_the_row_it_names_starts` is what
            // says so.
            space().width(Length::Fixed(f32::from(node.depth()) * INDENT_PER_DEPTH)),
        ]
        .spacing(theme::S2)
        .align_y(Alignment::Center);

        if node.is_body() {
            line = line.push(space().width(Length::Fixed(DISCLOSURE)));
            if self.thumbnails {
                // One hash lookup, which is all a row may do -- the same
                // shape as `self.shown.get(index)` above. The cell was
                // allocated in `update`, by `publish_visibility`; `view` only
                // ever reads it, so nothing here can queue a render.
                //
                // The picture sits inside the styled well rather than
                // replacing it, with a pixel of padding, so the well's border
                // still frames the cell and a body with no cell to draw --
                // past the atlas's sixty-four layers -- degrades to the flat
                // placeholder this was before there were pictures.
                let inner: Element<'_, Message> = match self.thumbs.cell(node.id) {
                    Some(cell) => iced::widget::shader(ThumbnailCell::new(cell))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into(),
                    None => space().into(),
                };
                line = line.push(
                    container(inner)
                        .width(Length::Fixed(THUMBNAIL))
                        .height(Length::Fixed(THUMBNAIL))
                        .padding(1)
                        .style(theme::body_thumbnail),
                );
            }
        } else {
            // Folded reads as collapsed, because for the duration of the drag
            // it IS: the rows under it are not drawn, and a chevron still
            // pointing down over nothing would be the panel lying about its own
            // state.
            let chevron = if node.collapsed || facts.folded {
                icon::IconName::CaretRight
            } else {
                icon::IconName::CaretDown
            };
            line = line.push(
                crate::ui::icon_button(chevron, "Fold or unfold")
                    .drawing(crate::ui::Drawing::Inline)
                    .fitted(0.0)
                    .quiet()
                    .on_press(Message::Outliner(OutlinerMessage::FolderCollapseToggled(node.id))),
            );
        }

        // Whether a folder combines, or how a row joins one that does. See
        // `app/booleans.rs`.
        if let Some(chip) = self.boolean_chip(node) {
            line = line.push(chip);
        }

        // At most one row is being renamed, so this is one `NodeId` compare and
        // no allocation -- the field's text is already owned by the
        // application and is handed to the widget by reference.
        let typed = match &self.renaming {
            Some((id, typed)) if *id == node.id => Some(typed),
            _ => None,
        };
        let mut line = match typed {
            Some(typed) => line.push(
                text_input("name", typed)
                    .id(super::RENAME_FIELD)
                    .on_input(|text| Message::Outliner(OutlinerMessage::RenameEdited(text)))
                    .on_submit(Message::Outliner(OutlinerMessage::RenameSubmitted))
                    .padding(theme::PAD_FIELD)
                    .size(theme::LABEL_SIZE)
                    .width(Length::Fill),
            ),
            None => line.push(
                text(node.name.as_str()).size(theme::LABEL_SIZE).color(ink).width(Length::Fill),
            ),
        };

        if !node.is_body() {
            line = line
                .push(
                    text(count_label(facts.count)).size(theme::LABEL_SIZE).color(theme::TEXT_MUTE),
                )
                // A folder's own delete, and NOT a mode of the verb row's. The
                // verb row names the active body, which is always a body, so a
                // collapsed folder can never swallow a body delete -- that is
                // the ZBrush hour-losing failure made unrepresentable rather
                // than remembered.
                .push(
                    crate::ui::icon_button(icon::IconName::Trash, "Delete this folder")
                        .drawing(crate::ui::Drawing::Inline)
                        .fitted(theme::PAD_CHOICE)
                        .quiet()
                        .on_press(Message::Outliner(OutlinerMessage::FolderDeleted(node.id))),
                );
        }

        // The solo circle, on the active row and on the folders holding it and
        // nowhere else. Sixty-four rows each offering to solo is sixty-four
        // targets for one mode; one target beside the row that already means
        // "this is what I am working on" is the same idea the verb row is built
        // on. It rides the eye's capture mechanism, so pressing it does not
        // also select or rename the row.
        if facts.soloable {
            let ring = if facts.soloed { theme::ACCENT } else { theme::TEXT_MUTE };
            line = line.push(
                crate::ui::icon_button(
                    icon::IconName::Solo,
                    if facts.soloed { "Leave solo" } else { "Solo" },
                )
                .drawing(crate::ui::Drawing::Inline)
                .fitted(theme::PAD_CHOICE)
                .quiet()
                .ink(ring)
                // A toggle, so the way in is also a way out and the button
                // never lies about what it will do. Escape and the header
                // indicator are the other two.
                .on_press(if facts.soloed {
                    Message::Outliner(OutlinerMessage::SoloExited)
                } else {
                    Message::Outliner(OutlinerMessage::SoloEntered(node.id))
                }),
            );
        }

        let line = line.push(
            crate::ui::icon_button(eye, "Show or hide")
                .drawing(crate::ui::Drawing::Inline)
                .fitted(theme::PAD_CHOICE)
                .quiet()
                .ink(eye_ink)
                .on_press(Message::Outliner(OutlinerMessage::VisibilityToggled(node.id))),
        );

        // Active outranks out-of-scope, and it has to: selecting a row solo is
        // not showing is allowed -- a view mode never vetoes a structural
        // operation -- and losing the selection marker in that state would leave
        // nothing anywhere saying where the brush will land.
        //
        // The drop target outranks BOTH, and only while the button is down: it
        // is the answer to "what happens if I let go now", and it is gone the
        // instant the pointer moves off. The row it lands on is very often the
        // active one, which is why it is an outline and not just the tint.
        let background = match (facts.drop_into, active, facts.in_scope) {
            (true, ..) => theme::body_row_drop_into,
            (false, true, _) => theme::body_row_active,
            (false, false, false) => theme::body_row_out_of_scope,
            (false, false, true) => theme::body_row,
        };

        let row_h = self.row_height();
        let area = mouse_area(
            container(line)
                .padding(Padding { top: 0.0, bottom: 0.0, left: 0.0, right: theme::S1 })
                .width(Length::Fill)
                // Fixed, so the fraction the drag reads is a fraction of a
                // height this panel chose rather than of whatever the content
                // came out at. See [`ROW_H`].
                .center_y(Length::Fixed(row_h))
                .style(background),
        )
        .on_press(Message::Outliner(OutlinerMessage::Selected(node.id)))
        // A DOUBLE click renames, and it is on the ROW rather than on the name.
        // `MouseArea::update` publishes `on_press` first and then the double
        // click (`mouse_area.rs:376-392`), so this selects the row AND starts
        // the rename, which is what Photoshop does. A single click cannot be
        // the gesture: the name is `Length::Fill` and therefore the row's main
        // target, so renaming on a single click there is renaming on every
        // attempt to select.
        //
        // The two rows-within-the-row that capture the press keep their
        // meaning for free: the eye's `button` captures it, so a double click
        // on the eye toggles twice and does not rename, and once a rename is in
        // flight the `text_input` captures it, so clicking inside the field
        // does not re-select the row underneath.
        //
        // *Deliberate shortcut:* this makes a double click on the THUMBNAIL
        // rename too, where Photoshop opens layer styles. Revisit when the
        // thumbnail gains an action of its own; drawing it gave it none.
        .on_double_click(Message::Outliner(OutlinerMessage::RenameBegan(node.id)));

        if !facts.dragging {
            // **No drag, no handler.** `on_move` takes a boxed closure, so
            // attaching one unconditionally is a heap allocation per visible
            // row per frame for a gesture that is not happening -- and iced
            // would publish a message on every idle pointer move over the list.
            return area.into();
        }
        // `on_enter` and `on_exit` are deliberately NOT used: the indicator is
        // decided by the FRACTION of the way down a row the pointer is, not by
        // crossing a row's edge, so the events that matter are the ones inside
        // a row rather than the ones between two.
        let area = area
            .on_move(move |point| {
                Message::Outliner(OutlinerMessage::RowDragged {
                    over: index,
                    fraction: (point.y / row_h).clamp(0.0, 1.0),
                })
            })
            .interaction(if facts.refusing {
                // The third indicator, and the one every shipped tree drag gets
                // wrong: an illegal gap draws NOTHING, so without the cursor
                // saying so the user reads "no line yet" as "keep going".
                iced::mouse::Interaction::NotAllowed
            } else {
                iced::mouse::Interaction::Grabbing
            });
        area.into()
    }

    /// How tall one row of the body list is laid out.
    ///
    /// One answer for the panel and for the drag, because the drag divides a
    /// pointer offset by it: two copies of this number is an indicator that
    /// drifts from the pointer down a long list.
    pub(super) fn row_height(&self) -> f32 {
        if self.thumbnails { ROW_H } else { ROW_H_BARE }
    }

    /// Which rows have the active body somewhere beneath them, by node
    /// position.
    ///
    /// One forward pass over the ancestor chain, which preorder makes a
    /// fixed-size array rather than a search -- the same shape
    /// `resolve_visibility` uses, and it allocates nothing: the array is
    /// [`hani_core::MAX_NODES`] bools on the stack.
    ///
    /// Only a COLLAPSED folder draws the marker off this, but the answer is
    /// computed for every row because knowing it per row is the expensive
    /// version: a subtree walk per row is `O(n^2)` at display rate.
    fn folders_holding_the_active_body(&self) -> [bool; hani_core::MAX_NODES] {
        let mut holds = [false; hani_core::MAX_NODES];
        let Some(active_at) = self.doc.index_of(self.doc.active()) else {
            return holds;
        };
        let mut chain = [0usize; hani_core::MAX_DEPTH as usize];
        for (index, node) in self.doc.nodes().iter().enumerate().take(active_at + 1) {
            let depth = usize::from(node.depth()).min(chain.len() - 1);
            chain[depth] = index;
            if index == active_at {
                for ancestor in chain.iter().take(depth) {
                    if let Some(slot) = holds.get_mut(*ancestor) {
                        *slot = true;
                    }
                }
            }
        }
        holds
    }

    /// "This body is large enough that undo may not be able to hold it."
    ///
    /// The size is in the question, because 512 MB is the reclaim allowance and
    /// a delete at or over it is exactly the delete that can be evicted before
    /// it can be undone. Modal on the same `modal_layer` as the unsaved-work
    /// prompt, for the reason documented there.
    pub(super) fn delete_card<'a>(
        &'a self,
        pending: &'a super::PendingDelete,
    ) -> Element<'a, Message> {
        let card = container(
            column![
                text(format!("Delete {}?", pending.name)).size(theme::TEXT_SIZE).color(theme::TEXT),
                text(format!(
                    "It holds {} and {:.0} MB. Undo keeps a deleted body only while it fits a \
                     {} MB allowance, so this may not be recoverable.",
                    if pending.bodies == 1 {
                        "one body".to_string()
                    } else {
                        format!("{} bodies", pending.bodies)
                    },
                    pending.bytes as f64 / (1024.0 * 1024.0),
                    hani_core::DEFAULT_RECLAIM_BUDGET / (1024 * 1024),
                ))
                .size(theme::CAPTION_SIZE)
                .color(theme::TEXT_MUTE),
                row![
                    answer_button(
                        "Delete",
                        Some(Message::Outliner(OutlinerMessage::DeleteConfirmed)),
                        theme::danger_button
                    ),
                    answer_button(
                        "Cancel",
                        Some(Message::Outliner(OutlinerMessage::DeleteCancelled)),
                        theme::tool_button
                    ),
                ]
                .spacing(theme::S3),
            ]
            .spacing(theme::S4)
            .width(Length::Fixed(420.0)),
        )
        .padding(theme::S5)
        .style(theme::menu_card);

        modal_layer(card)
    }

    /// "This merge records more than undo can be relied on to keep."
    ///
    /// Both halves of the size are in the question, because they are two
    /// different things a user can reason about: the bricks the merge changes
    /// are the overlap between the two bodies, and the consumed body is the
    /// whole of the one being merged down. A merge of two bodies that barely
    /// touch is nearly all the second number; one that fully overlaps is both,
    /// which is how it reaches six times the stroke budget.
    pub(super) fn merge_card<'a>(
        &'a self,
        pending: &'a super::PendingMerge,
    ) -> Element<'a, Message> {
        let mb = |bytes: usize| bytes as f64 / (1024.0 * 1024.0);

        let card = container(
            column![
                text(format!("Merge {} into {}?", pending.source_name, pending.target_name))
                    .size(theme::TEXT_SIZE)
                    .color(theme::TEXT),
                text(format!(
                    "Undoing it means keeping {:.0} MB: {:.0} MB of the bricks it changes and \
                     {:.0} MB for {}, which the merge consumes. History keeps one gesture only \
                     while it fits a {} MB budget, so this may not be recoverable.",
                    mb(pending.bytes),
                    mb(pending.stroke_bytes),
                    mb(pending.reclaim_bytes),
                    pending.source_name,
                    hani_core::DEFAULT_RECLAIM_BUDGET / (1024 * 1024),
                ))
                .size(theme::CAPTION_SIZE)
                .color(theme::TEXT_MUTE),
                row![
                    answer_button(
                        "Merge",
                        Some(Message::Outliner(OutlinerMessage::MergeConfirmed)),
                        theme::danger_button
                    ),
                    answer_button(
                        "Cancel",
                        Some(Message::Outliner(OutlinerMessage::MergeCancelled)),
                        theme::tool_button
                    ),
                ]
                .spacing(theme::S3),
            ]
            .spacing(theme::S4)
            .width(Length::Fixed(420.0)),
        )
        .padding(theme::S5)
        .style(theme::menu_card);

        modal_layer(card)
    }

    /// "This body is N loose parts. Here is what pressing Split would leave."
    ///
    /// **The count is the whole card**, and it is why this one is raised
    /// unconditionally where the delete and merge cards are raised on a size.
    /// Nothing in the panel can tell a user whether a body is one shell or four
    /// thousand, so a split that just ran would be an operation whose result is
    /// its own first piece of information -- on a document that now has sixty
    /// new rows in it.
    ///
    /// The second line is the sweep, and it names WHICH rule did it. "The rest
    /// are specks" and "your document has room for nine more rows" send a
    /// reader to completely different remedies, and only the second one can be
    /// answered by tidying up and pressing again.
    pub(super) fn split_card<'a>(
        &'a self,
        pending: &'a super::PendingSplit,
    ) -> Element<'a, Message> {
        let plan = &pending.plan;
        let detail = if plan.has_fragments() {
            let why = if plan.capped {
                format!(
                    "the document has room for only {} more bodies out of {}",
                    plan.kept,
                    hani_core::MAX_BODIES,
                )
            } else {
                format!("they are all under {:.0} mm³", hani_core::SIGNIFICANT_MM3)
            };
            format!(
                "The largest {} become bodies of their own, down to {:.1} mm³. The other {} go \
                 into one \u{201c}{} fragments\u{201d} body, because {why}.",
                plan.kept,
                plan.smallest_kept_mm3(),
                plan.swept(),
                pending.name,
            )
        } else {
            format!(
                "Each one becomes a body of its own, the largest {:.1} mm³ and the smallest \
                 {:.1} mm³.",
                plan.parts.first().map_or(0.0, |part| part.mm3),
                plan.smallest_kept_mm3(),
            )
        };

        let card = container(
            column![
                text(format!("{} is {} loose parts.", pending.name, plan.found()))
                    .size(theme::TEXT_SIZE)
                    .color(theme::TEXT),
                text(detail).size(theme::CAPTION_SIZE).color(theme::TEXT_MUTE),
                text(if plan.bodies() == 1 {
                    "One body replaces it, and one undo puts it back.".to_string()
                } else {
                    format!("{} bodies replace it, and one undo puts it back.", plan.bodies())
                })
                .size(theme::CAPTION_SIZE)
                .color(theme::TEXT_MUTE),
                row![
                    answer_button(
                        "Split",
                        Some(Message::Outliner(OutlinerMessage::SplitConfirmed)),
                        theme::danger_button
                    ),
                    answer_button(
                        "Cancel",
                        Some(Message::Outliner(OutlinerMessage::SplitCancelled)),
                        theme::tool_button
                    ),
                ]
                .spacing(theme::S3),
            ]
            .spacing(theme::S4)
            .width(Length::Fixed(420.0)),
        )
        .padding(theme::S5)
        .style(theme::menu_card);

        modal_layer(card)
    }
}

/// A folder's body count, as a string that was never formatted.
///
/// **A table and not `format!`, because this is read in a panel row.** `view()`
/// runs at display rate, so formatting a number here is one allocation per
/// folder per frame -- the mistake `detail_advice` is cached to avoid,
/// multiplied by the number of folders. A folder can hold at most
/// [`hani_core::MAX_BODIES`] bodies, so the whole range fits a literal table
/// and the lookup is free.
fn count_label(count: usize) -> &'static str {
    const LABELS: [&str; hani_core::MAX_BODIES + 1] = [
        "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16",
        "17", "18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "30", "31",
        "32", "33", "34", "35", "36", "37", "38", "39", "40", "41", "42", "43", "44", "45", "46",
        "47", "48", "49", "50", "51", "52", "53", "54", "55", "56", "57", "58", "59", "60", "61",
        "62", "63", "64",
    ];
    LABELS.get(count).copied().unwrap_or("many")
}

/// Where a row's first real column -- the chevron, or the blank standing in for
/// one -- begins, at a given depth.
///
/// **Four terms and not two, because [`Hani::body_row`] builds the offset out
/// of three widgets rather than one number**: its leading run is
/// `row![marker(MARKER), space(depth * INDENT_PER_DEPTH), ..].spacing(theme::S2)`,
/// so a spacing falls after the marker AND after the indent, and the second one
/// belongs to no child. Anything drawing at a row's depth without being a row of
/// that shape has to reproduce all four. Dropping the trailing `S2` lands half
/// an indent step short -- 6 px right of the depth above and 6 px left of the
/// depth named -- which is dead centre between the two depths the drop line
/// exists to tell apart.
fn row_content_x(depth: u8) -> f32 {
    MARKER + theme::S2 + f32::from(depth) * INDENT_PER_DEPTH + theme::S2
}

/// The two-pixel line that says where a dragged row would land, indented to the
/// depth it would take.
///
/// **The indent is the whole message.** A line between two rows says where in
/// the ORDER the block goes; only its indent says whose child it becomes, and
/// the two adjacent rows either side of a folder's last child name the same
/// gap at two different depths. A line with no indent would make the one
/// gesture that gets a row back out of a folder indistinguishable from the one
/// that keeps it in -- and a line at HALF a step is worse, because it reads as
/// ambiguous against both neighbours rather than as wrong. This row carries no
/// spacing of its own, so the whole offset is the one space.
fn drop_line<'a>(depth: u8) -> Element<'a, Message> {
    row![
        space().width(Length::Fixed(row_content_x(depth))),
        container(space()).width(Length::Fill).height(Length::Fixed(2.0)).style(theme::drop_line),
    ]
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The drop line lands ON the depth it names, not between two depths.
    ///
    /// **The one thing about this panel a headless test can still check and the
    /// eye cannot easily.** The line and the rows are laid out by different
    /// widgets: the rows get their offset from a marker, an indent and the
    /// `row`'s own spacing, and the line gets it from a single space. When they
    /// disagree the failure is 6 px of ambiguity in the only signal that
    /// distinguishes "stay in the folder" from "come out" -- exactly the
    /// ambiguity a folder's drop line is there to remove, and small enough to
    /// survive a visual pass.
    ///
    /// The expectation is spelled out from `body_row`'s children rather than
    /// calling [`row_content_x`] twice: this fails if either side moves.
    #[test]
    fn the_drop_line_starts_where_the_row_it_names_starts() {
        for depth in 0..hani_core::MAX_DEPTH {
            // `row![marker, indent].spacing(S2)`, walked left to right: the
            // marker, the spacing after it, the indent, and the spacing before
            // the first real column.
            let mut row_content = MARKER;
            row_content += theme::S2;
            row_content += f32::from(depth) * INDENT_PER_DEPTH;
            row_content += theme::S2;

            assert_eq!(
                row_content_x(depth),
                row_content,
                "the drop line at depth {depth} does not start where a depth-{depth} row does"
            );
        }

        // And one step per level, so no two depths can draw in the same place.
        assert_eq!(row_content_x(1) - row_content_x(0), INDENT_PER_DEPTH);
    }
}
