//! The list of files and texts that went between the phone and the PC, newest first.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;

const MAX_LISTED: usize = 50;

#[derive(Clone)]
pub struct Transfer {
    pub id: u64,
    pub name: String,
    pub to_pc: bool,
    pub state: State,
}

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    Moving { done: u64, total: Option<u64> },
    /// Saved on this PC.
    Saved(PathBuf),
    /// Saved in this folder on the phone.
    OnPhone(String),
    Text(String),
    Failed(String),
}

#[derive(Default)]
pub struct Transfers(Mutex<Listed>);

#[derive(Default)]
struct Listed {
    items: VecDeque<Transfer>,
    last_id: u64,
}

impl Transfers {
    /// Returns a number to report progress with.
    pub fn add(&self, name: &str, to_pc: bool, state: State) -> u64 {
        let mut listed = self.0.lock().unwrap();
        listed.last_id += 1;
        let id = listed.last_id;
        listed.items.push_front(Transfer { id, name: name.to_string(), to_pc, state });
        listed.items.truncate(MAX_LISTED);
        id
    }

    pub fn update(&self, id: u64, state: State) {
        if let Some(transfer) = self.0.lock().unwrap().items.iter_mut().find(|transfer| transfer.id == id) {
            transfer.state = state;
        }
    }

    /// Whether something is on its way in either direction: to this PC, and to the phone.
    pub fn moving(&self) -> (bool, bool) {
        let listed = self.0.lock().unwrap();
        let any = |to_pc: bool| listed.items.iter().any(|item| item.to_pc == to_pc && matches!(item.state, State::Moving { .. }));
        (any(true), any(false))
    }

    /// Numbers are not used again, because a file may still be reporting under one.
    pub fn clear(&self) {
        self.0.lock().unwrap().items.clear();
    }

    pub fn list(&self) -> Vec<Transfer> {
        self.0.lock().unwrap().items.iter().cloned().collect()
    }
}

impl State {
    pub fn describe(&self) -> String {
        match self {
            Self::Moving { done: 0, .. } => "Starting…".into(),
            Self::Moving { done, total: Some(total) } => format!("{} of {}", megabytes(*done), megabytes(*total)),
            Self::Moving { done, total: None } => megabytes(*done),
            Self::Saved(path) => path.display().to_string(),
            Self::OnPhone(folder) => format!("On your phone, in {folder}"),
            Self::Text(text) => text.lines().next().unwrap_or_default().to_string(),
            Self::Failed(reason) => format!("Didn't arrive: {reason}"),
        }
    }
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1e6)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_is_first_and_can_be_updated() {
        let transfers = Transfers::default();
        let first = transfers.add("a", true, State::Moving { done: 0, total: None });
        transfers.add("b", false, State::Moving { done: 0, total: None });
        transfers.update(first, State::OnPhone("x".into()));
        let list = transfers.list();
        assert_eq!((list[0].name.as_str(), list[1].name.as_str()), ("b", "a"));
        assert_eq!(list[1].state, State::OnPhone("x".into()));
        assert_eq!(transfers.moving(), (false, true));
    }

    #[test]
    fn progress_is_readable() {
        assert_eq!(State::Moving { done: 1_500_000, total: Some(3_000_000) }.describe(), "1.5 MB of 3.0 MB");
    }
}
