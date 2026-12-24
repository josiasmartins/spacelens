//! Removal flow: confirm (with warnings), move to the Recycle Bin, and offer permanent deletion
//! for what does not fit in it.

use super::*;

/// The confirmation that is currently open.
pub struct Pending {
    /// Selected files that Windows or a program relies on, most dangerous first.
    pub risks: Vec<(PathBuf, Risk)>,
    pub whole_group: bool,
    /// The user ticked "I understand the risk".
    pub acknowledged: bool,
}

impl Pending {
    pub fn allowed(&self) -> bool {
        self.risks.is_empty() || self.acknowledged
    }
}

impl App {
    pub(super) fn risk_of(&self, path: &Path) -> Option<Risk> {
        protect::assess(path, self.system_root.as_deref())
    }

    pub(super) fn open_confirm(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        let mut risks: Vec<(PathBuf, Risk)> =
            self.selected.keys().filter_map(|p| self.risk_of(p).map(|r| (p.clone(), r))).collect();
        risks.sort_by(|a, b| b.1.level.cmp(&a.1.level).then_with(|| a.0.cmp(&b.0)));
        let whole_group = self.dupes.iter().any(|g| g.files.iter().all(|f| self.selected.contains_key(&f.path)));
        self.pending = Some(Pending { risks, whole_group, acknowledged: false });
    }

    /// The "move to Recycle Bin" button. Does nothing while a warning is not acknowledged.
    pub(super) fn confirm_removal(&mut self) {
        if !self.pending.as_ref().is_some_and(Pending::allowed) {
            return;
        }
        self.pending = None;
        let selected: HashMap<PathBuf, u64> = self.selected.drain().collect();
        let paths: Vec<PathBuf> = selected.keys().cloned().collect();
        let outcome = discard::discard(&paths, &self.discard_mode);
        self.too_large = outcome
            .failed
            .iter()
            .filter(|(_, why)| *why == Failure::TooLarge)
            .filter_map(|(p, _)| selected.get(p).map(|&size| (p.clone(), size)))
            .collect();
        self.apply(outcome, "movido(s) para a Lixeira");
    }

    /// The user agreed to delete, for good, what did not fit in the Recycle Bin.
    pub(super) fn delete_too_large(&mut self) {
        let paths: Vec<PathBuf> = std::mem::take(&mut self.too_large).into_iter().map(|(p, _)| p).collect();
        if !paths.is_empty() {
            let outcome = discard::delete_permanently(&paths);
            self.apply(outcome, "apagado(s) permanentemente");
        }
    }

    /// Drops deleted files from the scan results, the duplicates and the selection.
    pub(super) fn forget(&mut self, gone: HashSet<PathBuf>) {
        if let Some(data) = self.data.take() {
            self.data = Some(scan::without(data, &gone));
        }
        for g in &mut self.dupes {
            g.files.retain(|f| !gone.contains(&f.path));
        }
        self.dupes.retain(|g| g.files.len() > 1);
        self.selected.retain(|p, _| !gone.contains(p));
        self.cache_key.clear();
        self.removed.extend(gone);
    }

    /// Updates every list and tells the user what happened.
    fn apply(&mut self, outcome: discard::Outcome, verb: &str) {
        let (count, failed) = (outcome.removed.len(), outcome.failed);
        self.forget(outcome.removed);
        let mut text = format!("{} item(ns) {verb}.", count);
        if let Some((path, why)) = failed.first() {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            text += &format!(" {} não removido(s): {name} {}", failed.len(), why.explain());
            text += if failed.len() > 1 { " (e outros)." } else { "." };
        }
        self.message = Some((text, failed.is_empty()));
    }
}
