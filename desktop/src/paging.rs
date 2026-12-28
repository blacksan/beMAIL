//! The list asks for rows a page at a time and keeps only a few pages.

use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Range;

pub const PAGE: usize = 64;
const PAGES_KEPT: usize = 6;

pub struct Pages<R> {
    pages: HashMap<usize, Vec<R>>,
    order: VecDeque<usize>,
    loading: HashSet<usize>,
}

impl<R> Default for Pages<R> {
    fn default() -> Self {
        Self {
            pages: HashMap::new(),
            order: VecDeque::new(),
            loading: HashSet::new(),
        }
    }
}

impl<R> Pages<R> {
    pub fn row(&self, ix: usize) -> Option<&R> {
        self.pages.get(&(ix / PAGE))?.get(ix % PAGE)
    }

    /// The page to fetch for row `ix`, once: `None` if it is here or on its way.
    pub fn request(&mut self, ix: usize) -> Option<usize> {
        let page = ix / PAGE;
        (!self.pages.contains_key(&page) && self.loading.insert(page)).then_some(page)
    }

    /// The positions page `page` covers in a list of `len`.
    pub fn span(page: usize, len: usize) -> Range<usize> {
        (page * PAGE).min(len)..((page + 1) * PAGE).min(len)
    }

    pub fn put(&mut self, page: usize, rows: Vec<R>) {
        self.loading.remove(&page);
        if self.pages.insert(page, rows).is_none() {
            self.order.push_back(page);
        }
        while self.order.len() > PAGES_KEPT {
            if let Some(old) = self.order.pop_front() {
                self.pages.remove(&old);
            }
        }
    }

    /// A fetch failed; a later frame may ask again.
    pub fn failed(&mut self, page: usize) {
        self.loading.remove(&page);
    }

    pub fn rows_mut(&mut self) -> impl Iterator<Item = &mut R> {
        self.pages.values_mut().flatten()
    }

    pub fn rows(&self) -> impl Iterator<Item = &R> {
        self.pages.values().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_asked_for_once() {
        let mut pages: Pages<usize> = Pages::default();
        assert_eq!(pages.request(130), Some(2));
        assert_eq!(pages.request(131), None);
        pages.put(2, (128..192).collect());
        assert_eq!(pages.row(130), Some(&130));
        assert_eq!(pages.request(130), None);
    }

    #[test]
    fn old_pages_are_dropped() {
        let mut pages: Pages<usize> = Pages::default();
        for page in 0..10 {
            pages.put(page, vec![page]);
        }
        assert_eq!(pages.row(0), None);
        assert_eq!(pages.row(9 * PAGE), Some(&9));
        assert_eq!(pages.rows().count(), PAGES_KEPT);
        // A dropped page can be fetched again.
        assert_eq!(pages.request(0), Some(0));
    }

    #[test]
    fn the_last_page_is_short() {
        assert_eq!(Pages::<()>::span(1, 70), 64..70);
        assert_eq!(Pages::<()>::span(3, 70), 70..70);
    }
}
