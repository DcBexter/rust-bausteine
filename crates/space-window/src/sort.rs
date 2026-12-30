//! What the lists are sorted by: what `space` can do, and what only a list on the screen has.

use crate::MOST_ROWS;
use space::search::{self, By, Hits, Order, Query};
use space::tree::Tree;

/// What stands in a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    By(By),
    /// How much it is of what lies beside it.
    Share,
    /// Where a file lies.
    Folder,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Sorted {
    pub key: Key,
    pub up: bool,
}

impl Default for Sorted {
    fn default() -> Self {
        Order::default().into()
    }
}

impl From<Order> for Sorted {
    fn from(o: Order) -> Self {
        Sorted { key: Key::By(o.by), up: o.up }
    }
}

impl Sorted {
    /// After a click on the head of this column: names from A, numbers from the largest, and with the next click the other
    /// way round.
    pub fn clicked(self, key: Key) -> Sorted {
        let names = matches!(key, Key::By(By::Name) | Key::Folder);
        Sorted { key, up: if key == self.key { !self.up } else { names } }
    }

    /// The same for `space`. Among its neighbours the one that takes up more has the larger share. `None` for folders.
    pub fn order(self) -> Option<Order> {
        let by = match self.key {
            Key::By(by) => by,
            Key::Share => By::Alloc,
            Key::Folder => return None,
        };
        Some(Order { by, up: self.up })
    }
}

/// The first files of the search in this order.
pub(crate) fn files(tree: &Tree, query: &Query, only: Option<u32>, sorted: Sorted) -> Hits {
    if let Some(order) = sorted.order() {
        return search::files(tree, query, only, order, MOST_ROWS);
    }
    let names = Order { by: By::Name, up: true };
    let mut hits = search::files(tree, query, only, names, tree.len());
    sort_by_folder(&places(tree), tree, &mut hits.ids, sorted.up);
    hits.ids.truncate(MOST_ROWS);
    hits
}

/// Files of the same folder stay in the order they are in.
pub(crate) fn sort_by_folder(places: &[u32], tree: &Tree, ids: &mut [u32], up: bool) {
    ids.sort_by_key(|&i| {
        let place = places[tree.node(i).parent as usize];
        if up { place } else { !place }
    });
}

/// Of each folder where it stands when all are sorted by their path.
pub(crate) fn places(tree: &Tree) -> Vec<u32> {
    let (mut places, mut next, mut stack) = (vec![0; tree.len()], 0, vec![tree.root]);
    while let Some(dir) = stack.pop() {
        places[dir as usize] = next;
        next += 1;
        let mut dirs: Vec<u32> = tree.kids(dir).iter().copied().filter(|&i| tree.node(i).is_dir()).collect();
        // the last one is taken first
        Order { by: By::Name, up: false }.sort(tree, &mut dirs);
        stack.extend(dirs);
    }
    places
}
