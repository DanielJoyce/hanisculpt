// SPDX-License-Identifier: AGPL-3.0-only

//! What is typed into the number fields and not entered (issue 459).
//!
//! A draft is kept by the [`Field`] it is typed in: the surface the field is
//! drawn on, its name, and which thing of several it is a number of. So the
//! radius on the bar and the radius on the dock have a draft each (issue
//! 348), and a number of one light is not shown under another.
//!
//! A draft lasts until one of these, and through anything else done:
//!
//! - its number is set, by *Enter* or by its slider (`Message::FieldSet`);
//! - *Escape* in the field;
//! - its number changes by any other road. A draft knows the value it was
//!   typed over, and is none for a number that is no longer that. So what
//!   changes a number need not know who draws it, and what changes another
//!   leaves the draft alone (issue 365);
//! - another document is put in place (`Hani::replace_document`), whose
//!   rows and layers are numbered as this one's were;
//! - its field is not on the screen any more, which the view says
//!   ([`Drafts::begin_view`]): one drawn again later starts at its value.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};

/// Where a number is drawn, for the few drawn in more than one place at once.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Surface {
    /// The dock, and every card that shares no number with it.
    #[default]
    Panel,
    /// The bar over the viewport.
    Bar,
    /// A card at the pointer: the tool menu, the palette.
    Pointer,
}

/// One number field: what its draft and its owed release are kept under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Field {
    pub name: &'static str,
    /// Which thing it is a number of, where the field shows one of several.
    pub of: u64,
    pub on: Surface,
}

impl Field {
    /// The field `name` for the thing `of`, a number that stays the thing's
    /// while the list it is in moves.
    pub fn of(name: &'static str, of: u64) -> Self {
        Self { of, ..name.into() }
    }

    pub fn on(self, on: Surface) -> Self {
        Self { on, ..self }
    }
}

impl From<&'static str> for Field {
    fn from(name: &'static str) -> Self {
        Self { name, of: 0, on: Surface::Panel }
    }
}

/// What is typed in a field, and the value the number had then.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub typed: String,
    pub over: f32,
}

/// What is being typed into number fields. See the module documentation.
#[derive(Debug, Default)]
pub struct Drafts {
    typed: HashMap<Field, Draft>,
    /// The surface being drawn.
    on: Cell<Surface>,
    /// The fields with a draft that the last view drew, until it is read.
    drawn: RefCell<Option<HashSet<Field>>>,
}

impl Drafts {
    /// Draw with every number made by `draw` on the surface `on`.
    pub fn drawing<T>(&self, on: Surface, draw: impl FnOnce() -> T) -> T {
        let was = self.on.replace(on);
        let drawn = draw();
        self.on.set(was);
        drawn
    }

    /// The surface being drawn.
    pub fn surface(&self) -> Surface {
        self.on.get()
    }

    /// What is typed in `field`, over the value its number still has.
    pub fn over(&self, field: Field, value: f32) -> Option<&str> {
        let draft = self.typed.get(&field)?;
        (draft.over.to_bits() == value.to_bits()).then_some(draft.typed.as_str())
    }

    pub fn typed(&mut self, field: Field, draft: Draft) {
        self.typed.insert(field, draft);
    }

    pub fn drop_draft(&mut self, field: Field) {
        self.typed.remove(&field);
    }

    /// Let go of what is typed under any of `names`, wherever and of
    /// whichever thing: what they were numbers of has been put in another's
    /// place, which may have the same values.
    pub fn drop_all_of(&mut self, names: &[&str]) {
        self.typed.retain(|field, _| !names.contains(&field.name));
    }

    /// Let go of all of it: another document is in place.
    pub fn drop_all(&mut self) {
        self.typed.clear();
    }

    /// A view of the whole interface begins.
    pub fn begin_view(&self) {
        *self.drawn.borrow_mut() = Some(HashSet::new());
    }

    /// `field` was drawn with what is typed in it.
    pub(super) fn drew(&self, field: Field) {
        if let Some(drawn) = &mut *self.drawn.borrow_mut() {
            drawn.insert(field);
        }
    }

    /// Let go of what was typed in a field the last view did not draw. Asked
    /// before each message; nothing if no view was made since.
    pub fn forget_undrawn(&mut self) {
        if let Some(drawn) = self.drawn.take() {
            self.typed.retain(|field, _| drawn.contains(field));
        }
    }
}

#[cfg(test)]
impl Drafts {
    pub fn is_empty(&self) -> bool {
        self.typed.is_empty()
    }

    /// What is typed in `field`, whatever its number is now.
    pub fn get(&self, field: impl Into<Field>) -> Option<&str> {
        self.typed.get(&field.into()).map(|draft| draft.typed.as_str())
    }
}
