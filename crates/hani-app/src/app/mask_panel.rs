// SPDX-License-Identifier: AGPL-3.0-only

//! The mask's controls, on the Space card and in the Tool tab, and the card
//! over the viewport that says what is masked. What they do is
//! `app/mask_ops.rs`.

use hani_core::{MaskFilter, PatternKind};
use iced::widget::{button, checkbox, column, container, opaque, row, text};
use iced::{Element, Length};

use super::Hani;
use crate::app::{MaskCard, MaskGenerator, MaskMessage};
use crate::message::Message;
use crate::theme;

impl Hani {
    /// The standing mask card, over the viewport, whenever anything is masked.
    ///
    /// See [`MaskCard`] for why it exists and why it is
    /// unconditional. This is the layout half; the two things worth reading
    /// here are the `opaque` and the absence of any formatting.
    ///
    /// # It MUST be `opaque`, and "a `stack!` child captures" is not true
    ///
    /// Capture only happens where a child actually captures. `Button` does, so
    /// the three verb buttons below are safe; everything else on this card is a
    /// `container` and a `text`, and neither captures anything.
    /// `Stack::update` levitates the cursor for the layers below only when the
    /// upper child's `mouse_interaction` is non-`None`
    /// (`iced_widget-0.14.2/src/stack.rs:266-273`), and both of those return
    /// `Interaction::None`. So without this wrapper a press on the card's
    /// padding falls straight through to the shader and starts a stroke on the
    /// model behind it: this project's own recorded gotcha, walked back into.
    /// `opaque` captures presses only, only inside its bounds, which is legal
    /// under the rule the viewport is written to; see
    /// [`super::cards::modal_layer`].
    ///
    /// # The three reflex verbs, and why only when the card names this body
    ///
    /// Invert, Clear and Split off are here so that the things a user reaches
    /// for mid-sculpt are one click away without a chord or a menu. They act on
    /// the ACTIVE body, so they are shown only when the percentage above them is
    /// about the active body: a card that is up purely because something is
    /// masked OFF screen would otherwise offer to clear a mask that is not
    /// there. See [`MaskCard::names_the_active_body`].
    ///
    /// **Split off is here because this card is the only mask surface that
    /// survives the tool being disarmed.** `mask_block`'s own copy of it is
    /// behind `self.tool == Tool::Mask` AND an open tool menu, and a ctrl cut
    /// drag lands in `Tool::Sculpt` (`put_cut_down`), so that gate is shut before
    /// the status line naming the verb can even be read. It was named as being
    /// in the BODIES panel, which has no such button -- the Split icon there is
    /// `OutlinerMessage::Split`, a different operation -- and a beta user hunted for
    /// it within an hour of the repository going public.
    ///
    /// It is NOT gated any more tightly than its two siblings, and that is
    /// deliberate rather than an omission: `split_the_mask_off` answers every
    /// bad case with a status line saying why -- no mask, a mask covering the
    /// whole body, a body off screen, a mask that does not divide it -- so an
    /// enabled button can refuse but can never quietly do the wrong thing.
    /// Gating it on `Document::split_masked_guard` instead would put a walk of
    /// the document on the `view()` path, which the section below forbids.
    ///
    /// # Nothing here computes or formats
    ///
    /// Both strings arrive built. `view()` runs at display rate, and a
    /// percentage worked out in here would be a pass over the mask every frame.
    pub(super) fn mask_card<'a>(&self, card: &'a MaskCard) -> Element<'a, Message> {
        let mut body =
            column![text(card.headline.as_str()).size(theme::TEXT_SIZE_SMALL).color(theme::MASK)]
                .spacing(theme::S1);
        if !card.off_screen.is_empty() {
            body = body.push(
                text(card.off_screen.as_str()).size(theme::CAPTION_SIZE).color(theme::TEXT_MUTE),
            );
        }
        if !card.elsewhere.is_empty() {
            body = body.push(
                text(card.elsewhere.as_str()).size(theme::CAPTION_SIZE).color(theme::TEXT_MUTE),
            );
        }
        if card.names_the_active_body() {
            let verb = |label: &'static str, what: Option<&'static str>, message: Message| {
                crate::ui::tip_maybe(
                    button(text(label).size(theme::CAPTION_SIZE))
                        .padding(theme::S1)
                        .style(theme::tool_button)
                        .on_press(message),
                    what,
                )
            };
            // Split off last, because it changes the document's shape where the
            // other two only change the mask sitting on it.
            body = body.push(
                row![
                    verb("invert", None, Message::Mask(MaskMessage::Inverted)),
                    verb("clear", None, Message::Mask(MaskMessage::Cleared)),
                    verb(
                        "split off",
                        Some("Makes the masked part a body of its own"),
                        Message::Mask(MaskMessage::SplitOff)
                    ),
                ]
                .spacing(theme::S2),
            );
        }
        opaque(container(body).padding(theme::S3).style(theme::overlay_card))
    }

    /// The mask's own controls, in place of the PATTERN block.
    ///
    /// # The pattern is still live here, and that is why it is still named here
    ///
    /// Masking keeps the pattern deliberately -- it is ZBrush's alpha masking
    /// and it costs nothing, because a pattern is already a multiplier in
    /// 0..1 and so is a mask. But this block REPLACES the pattern's controls,
    /// so without the readout at the foot the pattern would go on multiplying
    /// into every mask stamp with nothing on screen saying which one. That is
    /// worse than switching it off, which is why the answer is a line of text
    /// and not a `PatternKind::None`. **Do not "fix" the missing pattern row by
    /// disabling the pattern.**
    ///
    /// # What the toggle does and does not reach
    ///
    /// The tint, and only the tint. The standing mask card is built in
    /// `refresh_mask_card` from the document alone and consults neither of
    /// these, so switching the tint off cannot produce a masked body with
    /// nothing on screen to say so. Both are session state and neither dirties
    /// the document.
    ///
    /// # Seven verbs in a two-column grid, and one slider
    ///
    /// Clear, Invert and Mask All happen on the press: all three are O(1) and
    /// there is nothing to drag. Blur, Sharpen, Grow and Shrink choose which
    /// filter the ONE absolute amount slider below them drives. Two columns
    /// rather than one row of four, and not only for the plan's sake: the four
    /// across the 178 px this block gets is 44 px a button, and "Sharpen" does
    /// not fit in it -- the falloff row above gets away with the same layout
    /// because its longest label is a character shorter.
    ///
    /// One shared slider rather than four labelled ones, because `const HEIGHT`
    /// is sized once for the whole block and four of them is 160 px of it.
    ///
    /// **The amount slider sits at zero between gestures and that is not a
    /// bug.** The filter is absolute, so the amount belongs to the drag and not
    /// to the document; leaving it at 1.0 would re-blur an already-blurred mask
    /// the instant the next grab touched it.
    pub(super) fn mask_block(&self) -> Element<'_, Message> {
        let mut block = column![text("Mask").size(theme::LABEL_SIZE).color(theme::TEXT_DIM)]
            .spacing(theme::S1)
            .extend(self.mask_controls(true));

        if self.brush.pattern.kind != PatternKind::None {
            block = block.push(
                text(format!("Pattern: {}", self.brush.pattern.kind.label()))
                    .size(theme::LABEL_SIZE)
                    .color(theme::TEXT_MUTE),
            );
        }

        block.into()
    }

    /// The amount of the last mask filter. `on_release` is what makes the
    /// whole drag ONE undo entry, and an amount entered one too: every
    /// step re-applies from the same snapshot, and the release is where
    /// that snapshot goes into history.
    pub(super) fn mask_amount_number(&self) -> crate::ui::Number<'_> {
        crate::ui::number(
            &self.drafts,
            "mask.amount",
            "Amount",
            self.mask_amount,
            super::mask_ops::AMOUNT_SPEC,
            |amount| Message::Mask(MaskMessage::AmountChanged(amount)),
        )
        .on_release(Message::Mask(MaskMessage::AmountReleased))
    }

    /// The mask's controls, one wiring for both places they are drawn: the
    /// Space card's mask block above, and the dock's MASK on the Tool tab
    /// (issue 270, piece 3a). The card has *Show mask* among them
    /// (`with_shown`); the dock leaves it to DISPLAY on the Scene tab, which
    /// is there whatever is in hand, so that it has one home in the dock.
    pub(super) fn mask_controls(&self, with_shown: bool) -> Vec<Element<'_, Message>> {
        let verb = |label: &'static str, what: Option<&'static str>, message: Message| {
            crate::ui::tip_maybe(
                button(text(label).size(theme::LABEL_SIZE))
                    .width(Length::Fill)
                    .style(theme::tool_button)
                    .on_press(message),
                what,
            )
        };

        let filter = |which: MaskFilter| {
            crate::ui::tip(
                button(text(which.label()).size(theme::LABEL_SIZE))
                    .width(Length::Fill)
                    .style(if which == self.mask_filter {
                        theme::tool_button_active
                    } else {
                        theme::tool_button
                    })
                    .on_press(Message::Mask(MaskMessage::FilterChosen(which))),
                super::tips::MASK_FILTER,
            )
        };

        // A generator is a press and never a drag: unlike the four filters it
        // has no amount, so there is nothing to hold open and nothing to commit
        // on release. What it reads instead are the two sliders below it, which
        // is why they sit under the row rather than one per button.
        let generator = |which: MaskGenerator| {
            crate::ui::tip(
                button(text(which.label()).size(theme::LABEL_SIZE))
                    .width(Length::Fill)
                    .style(theme::tool_button)
                    .on_press(Message::Mask(MaskMessage::Generated(which))),
                super::tips::mask_generator(which),
            )
        };

        let mut controls: Vec<Element<'_, Message>> = vec![
            row![
                verb("Clear", None, Message::Mask(MaskMessage::Cleared)),
                verb("Invert", None, Message::Mask(MaskMessage::Inverted))
            ]
            .spacing(theme::S1)
            .into(),
            verb("Mask all", None, Message::Mask(MaskMessage::AllApplied)),
            row![filter(MaskFilter::Blur), filter(MaskFilter::Sharpen)].spacing(theme::S1).into(),
            row![filter(MaskFilter::Grow), filter(MaskFilter::Shrink)].spacing(theme::S1).into(),
            self.mask_amount_number().into(),
            // Not disabled when the tint is off: the slider is where a user who
            // turned it off finds out what they turned off, and moving it is
            // the obvious way to ask for it back.
            crate::ui::number(
                &self.drafts,
                "mask.tint",
                "Tint",
                self.mask_tint,
                super::mask_ops::TINT_SPEC,
                |tint| Message::Mask(MaskMessage::TintChanged(tint)),
            )
            .into(),
        ];
        if with_shown {
            controls.push(
                checkbox(self.show_mask)
                    .label("Show mask")
                    .on_toggle(|_| Message::Mask(MaskMessage::ShownToggled))
                    .text_size(theme::LABEL_SIZE)
                    .into(),
            );
        }
        controls.extend([
            text("Make one from the shape").size(theme::LABEL_SIZE).color(theme::TEXT_DIM).into(),
            MaskGenerator::ALL
                .into_iter()
                .fold(row![].spacing(theme::S1), |assembled, which| {
                    assembled.push(generator(which))
                })
                .into(),
            // In MILLIMETRES, which is the whole of what makes this better than
            // ZBrush's: its cavity masking is resolution-relative and this is
            // not, so the number means the same thing after a resample.
            crate::ui::number(
                &self.drafts,
                "mask.feature",
                "Feature",
                self.mask_feature_mm,
                super::MASK_FEATURE_SPEC,
                |mm| Message::Mask(MaskMessage::FeatureChanged(mm)),
            )
            .into(),
            // In VOXELS with the millimetres beside it, and the other way round
            // would be wrong: the ceiling is twice the narrow band, which is a
            // property of the field and not of the model, so a millimetre
            // slider's maximum would move under a resample.
            crate::ui::number(
                &self.drafts,
                "mask.thinner",
                format!(
                    "Thinner than, {:.2} mm",
                    self.mask_thickness_voxels as f32 * self.doc.voxel_size()
                ),
                self.mask_thickness_voxels as f32,
                super::mask_ops::THINNER_SPEC,
                |voxels| Message::Mask(MaskMessage::ThicknessChanged(voxels)),
            )
            .into(),
            // Here rather than in the bodies panel's verb row, which is icons:
            // this is a mask operation, it reads with the verbs it belongs to,
            // and it costs no new icon and no new icon test.
            //
            // **This is not the copy a status line may name.** It is behind
            // `self.tool == Tool::Mask`, on the card AND in the dock's MASK,
            // and a ctrl cut drag disarms to `Tool::Sculpt`, so the gate is
            // shut by the time its status is read. The reachable surface after any masking
            // gesture is the mask card's `split off` -- see `mask_card`. Two
            // labels for one message is deliberate: this one sits among full
            // sentences, the card's among lower-case verbs.
            verb(
                "Split off the mask",
                Some("Makes the masked part a body of its own"),
                Message::Mask(MaskMessage::SplitOff),
            ),
        ]);
        controls
    }
}
