//! Tests of `ffx-gui/src/details_window.rs`.

use super::*;

impl State {
    /// Compare with a save that isn't in a file.
    pub fn set_other(&mut self, save: Save) {
        self.tab = Tab::Compare;
        self.compare.other = Some(Other { path: PathBuf::new(), save, suspect: None });
    }
}

/// Open the window at the comparison with `path`.
pub fn compare_with(st: &mut State, path: &Path) {
    *st = State { open: true, tab: Tab::Compare, ..Default::default() };
    st.compare.choose(path);
}

/// Choose another file to compare with, as in the file dialog.
pub fn choose(st: &mut State, path: &Path) {
    st.compare.choose(path);
}

pub fn result(st: &State) -> Option<&Comparison> {
    st.compare.made.as_ref()?.result.as_ref().ok()
}

/// Whether anything of the other save is in memory.
pub fn loaded(st: &State) -> bool {
    let c = &st.compare;
    c.other.is_some() || c.made.is_some() || c.error.is_some()
}

pub fn error(st: &State) -> Option<&str> {
    st.compare.error.as_deref()
}
