//! The rules of DW. Not moved yet (block 5): the Python of 6.2.0 judges. What is not built has no opinion, and says so.
use crate::platform::Call;

pub enum Opinion {
    /// Nothing was looked at. Never to be read as "nothing was found".
    NotBuilt,
}

pub fn look(_call: &Call) -> Opinion {
    Opinion::NotBuilt
}
