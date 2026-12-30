//! Undo and redo. The history compares the whole open save at the end of every frame, so every kind of edit is
//! covered without the tabs and windows knowing about it. It only ever changes what is open, never a file.
//!
//! Only the open save is kept whole. A step holds what differs from the state next to it.

use crate::patch::Bytes;
use crate::pending::{self, Pending};
use eframe::egui::{self, Id, Key, KeyboardShortcut, Modifiers};
use ffx_core::changes::{self, Changes, Sign};
use ffx_core::language::Language;
use ffx_core::overdrive_modes::Counts;
use ffx_core::save::Save;
use ffx_core::translate::tr;

/// This many of the latest steps are always kept, however much memory they take.
pub const MIN_STEPS: usize = 200;
/// No more steps than this are kept.
pub const MAX_STEPS: usize = 1000;
/// Between the two, steps are kept as long as all of them together stay below this many bytes.
///
/// Most steps take less than 1 KB. The dearest, which put the whole sphere grid for everyone among the pending changes
/// or take it out again, are the only ones that can reach this.
pub const MEMORY: usize = 100_000_000;

/// Everything an edit can change.
#[derive(Clone)]
pub struct Snapshot {
    pub save: Save,
    pub pending: Pending,
    pub language: Option<Language>,
    pub counts: Counts,
}

impl Snapshot {
    /// The save with the pending sphere grid changes in it.
    pub fn applied(&self) -> Save {
        self.pending.shown(&self.save)
    }
}

/// The differences between two states. See `patch`.
#[derive(Clone)]
struct Patch {
    save: Bytes,
    pending: pending::Patch,
    language: Option<Language>,
    /// All of them, if any differ.
    counts: Option<Counts>,
}

impl Patch {
    /// What turns `from` into `to`.
    fn between(from: &Snapshot, to: &Snapshot) -> Patch {
        // Taken apart so that something new in a snapshot has to be added here too.
        let Snapshot { save, pending, language, counts } = to;
        Patch {
            save: Bytes::between(from.save.bytes(), save.bytes()),
            pending: pending::Patch::between(&from.pending, pending),
            language: *language,
            counts: (from.counts != *counts).then(|| counts.clone()),
        }
    }

    /// Turn one into the other, and this into the way back.
    fn swap(&mut self, s: &mut Snapshot) {
        self.save.swap(s.save.bytes_mut());
        self.pending.swap(&mut s.pending);
        std::mem::swap(&mut self.language, &mut s.language);
        if let Some(counts) = &mut self.counts {
            std::mem::swap(counts, &mut s.counts);
        }
    }

    /// How much memory it takes besides its own size.
    fn memory(&self) -> usize {
        self.save.memory() + self.pending.memory() + self.counts.as_ref().map_or(0, Counts::memory)
    }
}

/// What an edit is called.
#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub title: String,
    /// What it changed, if the title doesn't say.
    pub detail: String,
}

struct Step {
    name: Name,
    /// What to change to go back (or forward), starting from the state that the steps after this one lead to.
    patch: Patch,
}

impl Step {
    /// Roughly how much memory it takes.
    fn memory(&self) -> usize {
        size_of::<Step>() + self.name.title.capacity() + self.name.detail.capacity() + self.patch.memory()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Move {
    Undo,
    Redo,
}

impl Move {
    pub fn shortcut(self) -> KeyboardShortcut {
        match self {
            Move::Undo => KeyboardShortcut::new(Modifiers::COMMAND, Key::Z),
            Move::Redo => KeyboardShortcut::new(Modifiers::COMMAND, Key::Y),
        }
    }
}

#[derive(Default)]
pub struct History {
    /// The open save as of the last `record`.
    now: Option<Snapshot>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// The drag or typing that made the last step. What else it changes belongs to that step.
    open: Option<Id>,
}

impl History {
    /// Start over with a save that was just opened.
    pub fn new(now: Snapshot) -> History {
        History { now: Some(now), ..Default::default() }
    }

    /// The next step to undo or redo.
    pub fn next(&self, m: Move) -> Option<&Name> {
        match m {
            Move::Undo => self.undo.last(),
            Move::Redo => self.redo.last(),
        }
        .map(|s| &s.name)
    }

    /// The open save as of the last `record`.
    pub fn last(&self) -> Option<&Snapshot> {
        self.now.as_ref()
    }

    /// Whether the open save is byte for byte as last recorded.
    pub fn unchanged(&self, save: &Save, pending: &Pending, language: Option<Language>, counts: &Counts) -> bool {
        self.now.as_ref().is_some_and(|n| n.save.bytes() == save.bytes() && n.pending == *pending && n.language == language && n.counts == *counts)
    }

    /// The state before the edit that `gesture` is making, and the last one recorded. They are the same unless the edit made
    /// a step already.
    pub fn before(&self, gesture: Option<Id>) -> Option<(Snapshot, &Snapshot)> {
        let now = self.now.as_ref()?;
        let mut began = now.clone();
        if let Some(step) = self.undo.last().filter(|_| self.open.is_some() && self.open == gesture) {
            step.patch.clone().swap(&mut began);
        }
        Some((began, now))
    }

    /// Note which drag or typing is going on, if any. It makes one step however often it changes the value.
    pub fn follow(&mut self, gesture: Option<Id>) {
        if self.open != gesture {
            self.open = None;
        }
    }

    /// Note the open save after an edit, following `gesture`. `named` names the step outright; `button` is the
    /// button that was clicked.
    pub fn record(&mut self, now: Snapshot, gesture: Option<Id>, named: Option<String>, button: Option<String>) {
        self.follow(gesture);
        // The step that is still going on starts over from where it began.
        if let Some(mut step) = self.open.and_then(|_| self.undo.pop()) {
            let Some(mut before) = self.now.take() else { return };
            step.patch.swap(&mut before);
            if let Some(name) = name(&before, &now, named, button) {
                self.undo.push(Step { name, patch: Patch::between(&now, &before) });
                self.now = Some(now);
            } else {
                // The value was dragged or typed back to where it began.
                self.now = Some(before);
                self.replace_now(now);
                self.open = None;
            }
            return;
        }
        let Some(last) = self.now.as_ref() else { return };
        if let Some(name) = name(last, &now, named, button) {
            self.undo.push(Step { name, patch: Patch::between(&now, last) });
            self.now = Some(now);
            self.drop_oldest();
            self.redo.clear();
            self.open = gesture;
        } else {
            // Only the bookkeeping changed, such as pending changes that an export put into the save.
            self.replace_now(now);
        }
    }

    /// Put another state in the place of the last one, without a step. The steps next to it still lead where they did.
    fn replace_now(&mut self, now: Snapshot) {
        if let Some(last) = &self.now {
            for step in [self.undo.last_mut(), self.redo.last_mut()].into_iter().flatten() {
                let mut to = last.clone();
                step.patch.swap(&mut to);
                step.patch = Patch::between(&now, &to);
            }
        }
        self.now = Some(now);
    }

    fn drop_oldest(&mut self) {
        let mut memory: usize = self.undo.iter().map(Step::memory).sum();
        let mut drop = 0;
        while self.undo.len() - drop > MIN_STEPS && (self.undo.len() - drop > MAX_STEPS || memory > MEMORY) {
            memory -= self.undo[drop].memory();
            drop += 1;
        }
        self.undo.drain(..drop);
    }

    /// The save was written, which changes the stamp and more in it. That isn't an edit to undo.
    pub fn saved(&mut self, now: Snapshot) {
        self.replace_now(now);
        self.open = None;
    }

    /// Make a move. Returns what the open save becomes, and the name of the step.
    pub fn go(&mut self, m: Move) -> Option<(Snapshot, Name)> {
        let (from, to) = match m {
            Move::Undo => (&mut self.undo, &mut self.redo),
            Move::Redo => (&mut self.redo, &mut self.undo),
        };
        let now = self.now.as_mut()?;
        let mut step = from.pop()?;
        step.patch.swap(now);
        let name = step.name.clone();
        to.push(step);
        self.open = None;
        Some((now.clone(), name))
    }
}

/// What to call the edit between two states, or `None` if a file written from either would be the same.
fn name(before: &Snapshot, after: &Snapshot, named: Option<String>, button: Option<String>) -> Option<Name> {
    let (old, new) = (before.applied(), after.applied());
    let changes = changes::between(&old, &new, &[]).unwrap_or_default();
    let language = (before.language != after.language).then(|| tr!("Language: {language}", language = after.language.map_or(tr("leave as it is"), Language::name)));
    let mut count = usize::from(language.is_some());
    count += changes.characters.iter().flat_map(|c| &c.areas).chain(&changes.areas).map(|a| a.changes.len()).sum::<usize>();
    let summary = match (language, changes.is_empty()) {
        (None, true) if old.same_content(&new) => return None,
        // Such as the links on the sphere grid, which `changes` leaves out as they go along with the nodes.
        (None, true) => return Some(Name { title: named.or(button).unwrap_or(tr("Edit").into()), detail: String::new() }),
        (Some(l), true) => l,
        (None, false) => summary(&changes, count),
        (Some(l), false) => format!("{l} · {}", summary(&changes, count)),
    };
    // One change says more than the button that made it.
    Some(match named.or(button.filter(|_| count > 1)) {
        Some(title) => Name { title, detail: summary },
        None => Name { title: summary, detail: String::new() },
    })
}

/// "Tidus: Strength 15 ➡ 83" for one change, "Tidus: 3 stats · 2 items" for more.
fn summary(changes: &Changes, count: usize) -> String {
    match changes.groups().as_slice() {
        [(title, lines)] if count == 1 && lines.len() == 1 => {
            let mark = match lines[0].sign {
                _ if lines[0].text.contains('→') => "",
                Sign::Up => "+ ",
                Sign::Down => "− ",
                Sign::Other => "",
            };
            // The app's font has no "→".
            tr!("{name}: {text}", name = title, text = format!("{mark}{}", lines[0].text.replace('→', "➡")))
        }
        _ => changes.text(),
    }
}

/// What the user did in one frame, in any of the app's windows.
#[derive(Clone, Default)]
pub struct Input {
    /// The drag or typing going on.
    pub gesture: Option<Id>,
    /// The button that was clicked.
    pub button: Option<String>,
    /// Asked for with a button or a shortcut. The app makes them a frame later: a field that loses the focus
    /// writes its text once more in the next frame, which would bring back what was just undone.
    pub moves: Vec<Move>,
}

fn input_id() -> Id {
    Id::unique("history_input")
}

/// Undo or redo was clicked.
pub fn ask(ctx: &egui::Context, m: Move) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Input>(input_id()).moves.push(m));
}

/// The text field with the focus in this window.
fn field(ctx: &egui::Context) -> Option<Id> {
    ctx.memory(|m| m.focused()).filter(|&id| egui::TextEdit::load_state(ctx, id).is_some())
}

/// The field that had the focus after the last frame, and whether something was typed in it.
fn typed(ctx: &egui::Context) -> Option<(Id, bool)> {
    let id = typed_id(ctx);
    ctx.data(|d| d.get_temp(id))
}

/// Where `typed` is kept. Not to be called while `ctx` is locked, as in `data_mut`.
fn typed_id(ctx: &egui::Context) -> Id {
    Id::unique(("history_typed", ctx.viewport_id()))
}

/// Take the shortcuts pressed in this window. Every window calls this before it is drawn, so that a text field
/// doesn't act on them too.
///
/// Ctrl+Z belongs to a text field while something was typed in it, and to the history the rest of the time.
pub fn shortcuts(ctx: &egui::Context) {
    let field = field(ctx);
    if typed(ctx).is_some_and(|(id, typed)| typed && Some(id) == field) {
        return;
    }
    let shift_z = KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    // The one with Shift first: Ctrl+Z accepts it as well.
    for (shortcut, m) in [(shift_z, Move::Redo), (Move::Undo.shortcut(), Move::Undo), (Move::Redo.shortcut(), Move::Redo)] {
        for _ in 0..ctx.input_mut(|i| i.count_and_consume_key(shortcut.modifiers, shortcut.logical_key)) {
            ask(ctx, m);
        }
    }
}

/// Note what the user does in this window. Every window calls this once it is drawn, the main one last.
pub fn watch(ctx: &egui::Context) {
    let field = field(ctx);
    let last = typed(ctx).filter(|&(id, _)| Some(id) == field);
    if let Some(id) = field.filter(|_| last.is_none()) {
        // egui would keep the texts from the last time the field had the focus.
        if let Some(mut state) = egui::TextEdit::load_state(ctx, id) {
            state.clear_undoer();
            state.store(ctx, id);
        }
    }
    let types = |e: &egui::Event| match e {
        egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Cut | egui::Event::Ime(_) => true,
        egui::Event::Key { key, pressed: true, .. } => matches!(key, Key::Backspace | Key::Delete),
        _ => false,
    };
    let typed = last.is_some_and(|(_, typed)| typed) || ctx.input(|i| i.events.iter().any(types));
    let typed_id = typed_id(ctx);
    ctx.data_mut(|d| match field {
        Some(id) => drop(d.insert_temp(typed_id, (id, typed))),
        None => d.remove::<(Id, bool)>(typed_id),
    });

    let button = ctx.output(|o| {
        o.events.iter().rev().find_map(|e| match e {
            egui::output::OutputEvent::Clicked(w) if w.role == egui::Role::Button => w.label.clone(),
            _ => None,
        })
    });
    // A lone "×" says nothing.
    let button = button.map(|b| b.trim_end_matches(['…', '⏷', ' ']).to_string()).filter(|b| b.chars().count() > 2);
    let gesture = ctx.dragged_id().or(field).map(|id| id.with(ctx.viewport_id()));
    let leave = ctx.data_mut(|d| {
        let all = d.get_temp_mut_or_default::<Input>(input_id());
        all.gesture = all.gesture.or(gesture);
        all.button = all.button.take().or(button);
        !all.moves.is_empty()
    });
    // Undoing ends typing, or the field would keep showing its old text.
    if let Some(id) = field.filter(|_| leave) {
        ctx.memory_mut(|m| m.surrender_focus(id));
    }
}

/// What `watch` noted in this frame.
pub fn take_input(ctx: &egui::Context) -> Input {
    ctx.data_mut(|d| d.remove_temp(input_id())).unwrap_or_default()
}

#[cfg(test)]
#[path = "../tests/unit/history.rs"]
pub mod tests;
