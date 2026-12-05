//! History of successful state-changing commands.

use crate::data_structures::linked_list::LinkedList;

/// The kind of a recorded history entry. Only successful state-changing
/// operations appear here; cancelled and failed operations never reach this
/// enum because history is recorded inside the commit step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryKind {
    /// A successful `install <package>` command.
    Install,
    /// A successful `remove <package>` command.
    Remove,
    /// A successful `install-json <manifest>` command.
    InstallJson,
    /// A successful `install-file [path]` command.
    InstallFile,
}

impl HistoryKind {
    /// The literal command name shown in history output.
    pub fn label(&self) -> &'static str {
        match self {
            HistoryKind::Install => "install",
            HistoryKind::Remove => "remove",
            HistoryKind::InstallJson => "install-json",
            HistoryKind::InstallFile => "install-file",
        }
    }
}

/// One recorded command: its kind plus a short summary of what was affected
/// (e.g. the requested package names).
#[derive(Debug, Clone)]
pub struct HistoryEntry {
    kind: HistoryKind,
    detail: String,
}

impl HistoryEntry {
    pub(crate) fn new(kind: HistoryKind, detail: String) -> Self {
        HistoryEntry { kind, detail }
    }

    /// Which command produced this entry.
    pub fn kind(&self) -> HistoryKind {
        self.kind
    }

    /// Short summary of the affected packages.
    pub fn detail(&self) -> &str {
        &self.detail
    }
}

/// Maintains successful state-changing operations, newest first.
///
/// Storage is the hand-written [`LinkedList`]: `record` pushes at the front
/// (O(1)) and the display order "newest first" falls out of the list order
/// naturally - no sorting, no reversing at display time.
pub struct CommandHistory {
    entries: LinkedList<HistoryEntry>,
}

impl CommandHistory {
    /// Creates an empty history.
    pub fn new() -> Self {
        CommandHistory {
            entries: LinkedList::new(),
        }
    }

    /// Records a successful operation at the front of the list. O(1).
    pub fn record(&mut self, kind: HistoryKind, detail: String) {
        self.entries.push_front(HistoryEntry::new(kind, detail));
    }

    /// Iterates from newest to oldest.
    pub fn iter(&self) -> impl Iterator<Item = &HistoryEntry> {
        self.entries.iter()
    }

    /// Number of recorded operations.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if nothing was recorded yet.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl Default for CommandHistory {
    fn default() -> Self {
        CommandHistory::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_entry_comes_first() {
        let mut history = CommandHistory::new();
        history.record(HistoryKind::Install, String::from("app"));
        history.record(HistoryKind::Remove, String::from("x"));
        history.record(HistoryKind::InstallJson, String::from("ui"));
        let labels: Vec<&str> = history.iter().map(|e| e.kind().label()).collect();
        assert_eq!(labels, vec!["install-json", "remove", "install"]);
    }

    #[test]
    fn empty_history_behaves() {
        let history = CommandHistory::new();
        assert!(history.is_empty());
        assert_eq!(history.len(), 0);
        assert_eq!(history.iter().count(), 0);
    }
}
