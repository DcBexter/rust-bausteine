//! What the lists are sorted by: what `space` can do, and what only a list on the screen has.

use space::search::{By, Order};

/// What stands in a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    By(By),
    /// How much it is of what lies beside it.
    Share,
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
        let names = matches!(key, Key::By(By::Name | By::Folder));
        Sorted { key, up: if key == self.key { !self.up } else { names } }
    }

    /// The same for `space`. Among its neighbours the one that takes up more has the larger share.
    pub fn order(self) -> Order {
        let by = match self.key {
            Key::By(by) => by,
            Key::Share => By::Alloc,
        };
        Order { by, up: self.up }
    }
}
