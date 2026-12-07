//! The equalizer's pick rules, apart from the link (OPPO-PROTOCOL.md section 17). No I/O here.
//!  - Quick picks queued behind a write: only the last one is sent. A save with changes is kept.

use crate::oppo::driver::Cmd;
use crate::oppo::types::Preset;

/// A preset selection only: a built-in, or a custom preset saved unchanged.
fn is_pick(c: &Cmd, custom: &[Preset]) -> bool {
    match c {
        Cmd::EqBuiltIn(_) => true,
        Cmd::EqSave(p) => custom.contains(p),
        _ => false,
    }
}

/// For each queued command: true when it is sent. Every pick before the last pick is dropped.
pub fn sent(cmds: &[Cmd], custom: &[Preset]) -> Vec<bool> {
    let picks: Vec<bool> = cmds.iter().map(|c| is_pick(c, custom)).collect();
    let last = picks.iter().rposition(|&p| p);
    picks.iter().enumerate().map(|(i, &p)| !p || Some(i) == last).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_pick_is_sent_and_a_changed_save_is_kept() {
        let p = Preset { id: 4, name: "A".into(), freqs: vec![], gains: vec![], selected: false, tag: [0xFA, 6] };
        let changed = Preset { name: "B".into(), ..p.clone() };
        let cmds = [Cmd::EqBuiltIn(1), Cmd::EqSave(changed), Cmd::EqBuiltIn(2), Cmd::EqSave(p.clone())];
        assert_eq!(sent(&cmds, &[p]), [false, true, false, true]);
    }
}
