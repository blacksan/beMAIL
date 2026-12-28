//! Which messages are selected: click, Ctrl/Cmd-click, Shift-click and the arrow keys.

use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    ids: BTreeSet<i64>,
    /// The message the reader shows.
    pub lead: Option<i64>,
    /// Where a Shift range starts.
    anchor: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    One,
    Toggle,
    Range,
}

impl Selection {
    pub fn contains(&self, id: i64) -> bool {
        self.ids.contains(&id)
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Selected ids in list order.
    pub fn ordered(&self, list: &[i64]) -> Vec<i64> {
        list.iter()
            .copied()
            .filter(|id| self.ids.contains(id))
            .collect()
    }

    pub fn click(&mut self, list: &[i64], id: i64, click: Click) {
        match click {
            Click::One => {
                self.ids = BTreeSet::from([id]);
                self.lead = Some(id);
                self.anchor = Some(id);
            }
            Click::Toggle => {
                if self.ids.remove(&id) {
                    if self.lead == Some(id) {
                        self.lead = self.ordered(list).first().copied();
                    }
                } else {
                    self.ids.insert(id);
                    self.lead = Some(id);
                }
                self.anchor = Some(id);
            }
            Click::Range => {
                let anchor = self.anchor.or(self.lead).unwrap_or(id);
                let position = |wanted| list.iter().position(|other| *other == wanted);
                match (position(anchor), position(id)) {
                    (Some(a), Some(b)) => {
                        self.ids = list[a.min(b)..=a.max(b)].iter().copied().collect();
                        self.anchor = Some(anchor);
                    }
                    _ => self.ids = BTreeSet::from([id]),
                }
                self.lead = Some(id);
            }
        }
    }

    /// The arrow keys. Returns the row to scroll to.
    pub fn step(&mut self, list: &[i64], by: isize, extend: bool) -> Option<usize> {
        if list.is_empty() {
            return None;
        }
        let current = self
            .lead
            .and_then(|id| list.iter().position(|other| *other == id));
        let next = current.map_or(0, |ix| ix.saturating_add_signed(by).min(list.len() - 1));
        let click = if extend { Click::Range } else { Click::One };
        self.click(list, list[next], click);
        Some(next)
    }

    pub fn all(&mut self, list: &[i64]) {
        self.ids = list.iter().copied().collect();
        self.lead = self.lead.or_else(|| list.first().copied());
    }

    /// The list changed: forget what is gone.
    pub fn retain(&mut self, list: &[i64]) {
        let present: BTreeSet<i64> = list.iter().copied().collect();
        self.ids.retain(|id| present.contains(id));
        self.lead = self.lead.filter(|id| present.contains(id));
        self.anchor = self.anchor.filter(|id| present.contains(id));
    }
}

/// The message to open once `gone` leave the list: the next one, else the one before.
pub fn neighbour(list: &[i64], gone: &[i64]) -> Option<i64> {
    let gone: BTreeSet<i64> = gone.iter().copied().collect();
    let first = list.iter().position(|id| gone.contains(id))?;
    list[first..]
        .iter()
        .find(|id| !gone.contains(id))
        .or_else(|| list[..first].iter().rev().find(|id| !gone.contains(id)))
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: [i64; 5] = [10, 20, 30, 40, 50];

    #[test]
    fn click_toggle_and_range() {
        let mut s = Selection::default();
        s.click(&LIST, 20, Click::One);
        s.click(&LIST, 40, Click::Range);
        assert_eq!(s.ordered(&LIST), [20, 30, 40]);
        s.click(&LIST, 30, Click::Toggle);
        assert_eq!(s.ordered(&LIST), [20, 40]);
        assert_eq!(s.lead, Some(40));
        s.click(&LIST, 50, Click::Range);
        assert_eq!(s.ordered(&LIST), [30, 40, 50]);
    }

    #[test]
    fn arrows_move_and_extend() {
        let mut s = Selection::default();
        assert_eq!(s.step(&LIST, 1, false), Some(0));
        assert_eq!(s.step(&LIST, 1, false), Some(1));
        s.step(&LIST, 1, true);
        s.step(&LIST, 1, true);
        assert_eq!(s.ordered(&LIST), [20, 30, 40]);
        s.step(&LIST, -1, true);
        assert_eq!(s.ordered(&LIST), [20, 30]);
    }

    #[test]
    fn what_to_open_next() {
        assert_eq!(neighbour(&LIST, &[20]), Some(30));
        assert_eq!(neighbour(&LIST, &[40, 50]), Some(30));
        assert_eq!(neighbour(&LIST, &LIST), None);
        assert_eq!(neighbour(&LIST, &[99]), None);
    }

    #[test]
    fn gone_rows_leave_the_selection() {
        let mut s = Selection::default();
        s.all(&LIST);
        s.retain(&[20, 30]);
        assert_eq!(s.len(), 2);
        assert_eq!(s.lead, None);
    }
}
