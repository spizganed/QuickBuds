//! Raw packet log line formatting for reports.

use crate::session::Line;
use crate::types::hex;

/// The raw line, as Export saves it.
pub fn raw(l: &Line) -> String {
    match l.dir {
        "NOTE" => format!("{} {}", l.at, l.human.as_deref().unwrap_or("")),
        _ => format!("{} {} {}", l.at, l.dir, hex(&l.bytes)),
    }
}
