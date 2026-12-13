//! Which forms are loaded and visible.
//!
//! ```mermaid
//! stateDiagram-v2
//!     [*] --> Loaded: Load, or any use of its controls
//!     Loaded --> Visible: Show
//!     Visible --> Loaded: Hide
//!     Visible --> [*]: Unload
//!     Loaded --> [*]: Unload
//! ```

use std::ops::Range;

use super::{Happening, Machine, Pause, object};
use crate::{
    Fault, Value,
    image::{Op, Passing, Procedure},
    object::{Class, Event, Object},
};

/// What is known of a form.
#[derive(Debug)]
struct Form {
    /// The form and its controls as they were designed.
    objects: Range<usize>,
    /// Controls that the program has made.
    added: Vec<u32>,
    /// Whether `Form_Load` has begun, and it was not unloaded since.
    is_loaded: bool,
    /// Whether the user can see it, or is about to.
    is_visible: bool,
}

/// All forms.
#[derive(Debug, Default)]
pub struct Forms {
    /// Each of them.
    all: Vec<Form>,
    /// For every object, the index of its form in `all`.
    owners: Vec<usize>,
    /// Those that were shown as dialogs, each with the number of procedures at that time. The last
    /// of these procedures waits for it.
    dialogs: Vec<(u32, usize)>,
    /// All objects as they were designed.
    designed: Vec<Object>,
}

impl Forms {
    /// None of the forms is loaded yet.
    pub fn new(objects: &[Object]) -> Self {
        let mut all: Vec<Form> = Vec::new();
        let mut owners = Vec::new();

        for (index, object) in objects.iter().enumerate() {
            match all.last_mut() {
                Some(form) if object.class != Class::Form => form.objects.end = index + 1,
                _ => all.push(Form {
                    objects: index..index + 1,
                    added: Vec::new(),
                    is_loaded: false,
                    is_visible: false,
                }),
            }
            owners.push(all.len() - 1);
        }

        Self {
            all,
            owners,
            dialogs: Vec::new(),
            designed: objects.to_vec(),
        }
    }

    /// The form to which an object belongs.
    fn owner(&self, object: u32) -> &Form {
        &self.all[self.owners[object as usize]]
    }

    /// The same for changing it.
    fn owner_mut(&mut self, object: u32) -> &mut Form {
        &mut self.all[self.owners[object as usize]]
    }

    /// Puts a new object on the form to which `other` belongs.
    pub fn add(&mut self, object: u32, other: u32) {
        let owner = self.owners[other as usize];
        self.all[owner].added.push(object);

        let place = object as usize;
        if place < self.owners.len() {
            self.owners[place] = owner;
        } else {
            self.owners.push(owner);
        }
    }

    /// Takes such an object away again.
    pub fn remove(&mut self, object: u32) {
        self.owner_mut(object)
            .added
            .retain(|added| *added != object);
    }

    /// Whether the form is loaded to which an object belongs.
    pub fn is_loaded(&self, object: u32) -> bool {
        self.owner(object).is_loaded
    }

    /// How many forms are loaded.
    pub fn count(&self) -> usize {
        self.all.iter().filter(|form| form.is_loaded).count()
    }

    /// The dialogs, for [`Forms::set_dialogs`].
    pub fn dialogs(&self) -> Vec<(u32, usize)> {
        self.dialogs.clone()
    }

    /// Makes the dialogs the same as before.
    pub fn set_dialogs(&mut self, dialogs: Vec<(u32, usize)>) {
        self.dialogs = dialogs;
    }
}

impl Machine {
    /// Loads a form and shows it. This is how a program begins.
    pub fn open(&mut self, form: u32) {
        let state = self.forms.owner_mut(form);
        let is_new = !std::mem::replace(&mut state.is_loaded, true);
        state.is_visible = true;

        if is_new {
            self.fire(form, Event::Load);
        }
    }

    /// All controls on the form to which an object belongs. Those that were designed come first.
    #[must_use]
    pub fn controls(&self, object: u32) -> Vec<u32> {
        let form = self.forms.owner(object);
        let designed = form.objects.clone().skip(1);
        let designed = designed.filter_map(|index| u32::try_from(index).ok());

        designed.chain(form.added.iter().copied()).collect()
    }

    /// The forms that the user can see. If there is none any more, a program is over as soon as it has
    /// nothing to do.
    #[must_use]
    pub fn visible(&self) -> Vec<u32> {
        let forms = self.forms.all.iter().filter(|form| form.is_visible);

        forms
            .filter_map(|form| u32::try_from(form.objects.start).ok())
            .collect()
    }

    /// The form that blocks all others, because it was shown as a dialog.
    #[must_use]
    pub fn dialog(&self) -> Option<u32> {
        let mut dialogs = self.forms.dialogs.iter().rev();
        let found = dialogs.find(|(form, _)| self.forms.owner(*form).is_visible);

        found.map(|(form, _)| *form)
    }

    /// Whether a procedure waits for a dialog, and nothing else has to be done.
    pub(super) fn is_waiting(&self) -> bool {
        let depth = self.frames.len();
        let last = self.forms.dialogs.last();

        last.is_some_and(|(form, waiting)| *waiting == depth && self.forms.owner(*form).is_visible)
    }

    /// Lets the user close a form, after `Form_Unload`. Returns `false` if that is already about to
    /// happen, so the program may be stuck.
    pub fn close(&mut self, form: u32) -> bool {
        let event = (form, Event::Unload);
        let is_waiting = self.events.iter().any(|next| next.is(event));
        if is_waiting || self.frames.iter().any(|frame| frame.event == Some(event)) {
            return false;
        }
        self.events.push_back(Happening {
            object: form,
            event: Event::Unload,
            arguments: vec![Value::Integer(0)],
        });

        true
    }

    /// Loads the form to which an object belongs, if necessary. Returns whether `Form_Load` runs now.
    /// The current operation is repeated after that.
    pub(super) fn is_loading(&mut self, object: u32) -> Result<bool, Fault> {
        let form = self.forms.owner_mut(object);
        if form.is_loaded {
            return Ok(false);
        }
        form.is_loaded = true;
        let Ok(form) = u32::try_from(form.objects.start) else {
            return Ok(false);
        };

        self.next -= 1;
        let has_begun = self.handle_event(form, Event::Load, Vec::new())?;
        if !has_begun {
            self.next += 1;
        }

        Ok(has_begun)
    }

    /// Carries out `Show`. For a dialog, the operation is repeated until that is gone.
    #[inline(never)]
    pub(super) fn show(&mut self, form: u32) -> Result<Option<Pause>, Fault> {
        let depth = self.frames.len();
        let is_waiting = self.forms.dialogs.last() == Some(&(form, depth));

        if !is_waiting {
            if self.is_loading(form)? {
                return Ok(None);
            }
            if !self.pop().is_true()? {
                return self.show_beside(form).map(|()| None);
            }
            if self.forms.owner(form).is_visible {
                return Err(Fault::ALREADY_VISIBLE);
            }
            self.forms.owner_mut(form).is_visible = true;
            self.forms.dialogs.push((form, depth));
            // The operation finds the same values again.
            self.values.push(Value::Integer(-1));
        }

        if self.forms.owner(form).is_visible {
            self.next -= 1;
            self.yielding = Some(depth);
            return Ok(Some(Pause::Idle));
        }
        self.forms.dialogs.pop();
        self.pop();

        Ok(None)
    }

    /// Shows a form that does not block others.
    fn show_beside(&mut self, form: u32) -> Result<(), Fault> {
        let state = self.forms.owner(form);
        if !state.is_visible && self.dialog().is_some() {
            return Err(Fault::BEHIND_DIALOG);
        }
        self.forms.owner_mut(form).is_visible = true;

        Ok(())
    }

    /// Carries out the other operations of forms, which are loaded.
    #[inline(never)]
    pub(super) fn use_form(&mut self, op: Op) -> Result<(), Fault> {
        match op {
            Op::Hide(form) => self.forms.owner_mut(form).is_visible = false,
            Op::UnloadForm(form) => {
                let event = Some((form, Event::Unload));
                let is_unloading = self.frames.iter().any(|frame| frame.event == event);
                let arguments = vec![Value::Integer(0)];
                if self.forms.owner(form).is_loaded
                    && !is_unloading
                    && !self.handle_event(form, Event::Unload, arguments)?
                {
                    self.unload(form);
                }
            }
            // Whatever comes here was loaded before.
            _ => {}
        }

        Ok(())
    }

    /// Unloads a form after `Form_Unload`, unless that has cancelled it.
    pub(super) fn finish_unload(&mut self, form: u32, procedure: &Procedure, first: usize) {
        let is_cancelled = matches!(procedure.parameters[..], [Passing::Reference(_)])
            && self.memory.cells[first].is_true().unwrap_or(false);

        if !is_cancelled {
            self.unload(form);
        }
    }

    /// Makes a form as it was designed. Variables stay.
    pub(super) fn unload(&mut self, form: u32) {
        let state = self.forms.owner_mut(form);
        state.is_loaded = false;
        state.is_visible = false;
        let objects = state.objects.clone();
        for added in std::mem::take(&mut state.added) {
            self.release(added);
        }

        self.objects[objects.clone()].clone_from_slice(&self.forms.designed[objects.clone()]);
        self.content = object::contents(&self.objects);
        self.events
            .retain(|next| !objects.contains(&(next.object as usize)));
    }
}
