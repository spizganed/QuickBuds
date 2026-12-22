//! Decodes the packet lines of a QuickBuds report log again with the current core, so an old report reads like a new
//! one. Usage: `cargo run --example decode_log < report.log`. Prints each TX and RX line with the core's text, or
//! `UNKNOWN`, and at the end the commands that have no text. All log forms work: `TX[label]: AA ..`, `RX: AA .. (text)` and the old desktop form `TX AA ..`.

use std::collections::BTreeMap;
use std::io::Read;

use buds_core::protocol::decode;
use buds_core::types::{cmd_of, describe, describe_other, describe_tx, payload_of};

/// The direction and the frame bytes of a packet line, or None.
fn packet(line: &str) -> Option<(&'static str, Vec<u8>)> {
    let at = line.find("TX").or_else(|| line.find("RX"))?;
    let dir = if line[at..].starts_with("TX") { "TX" } else { "RX" };
    let rest = &line[at + 2..];
    let rest = rest.strip_prefix(|c| c == '[').map_or(rest, |r| r.split_once("]").map_or(r, |x| x.1));
    let hex = rest.strip_prefix(": ").or_else(|| rest.strip_prefix(' '))?.split(" (").next()?;
    let bytes: Option<Vec<u8>> = hex.split_whitespace().map(|h| u8::from_str_radix(h, 16).ok()).collect();
    bytes.filter(|b| b.len() >= 9 && b[0] == 0xAA).map(|b| (dir, b))
}

fn main() {
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).expect("read stdin");
    let mut unknown: BTreeMap<(&str, u16), usize> = BTreeMap::new();
    for line in text.lines() {
        let Some((dir, p)) = packet(line) else { continue };
        let human = if dir == "TX" { describe_tx(cmd_of(&p), payload_of(&p)) } else { decode(&p).as_ref().map(describe).or_else(|| describe_other(&p)) };
        match &human {
            Some(h) => println!("{dir} {:04X}  {h}", cmd_of(&p)),
            None => {
                println!("{dir} {:04X}  UNKNOWN {}", cmd_of(&p), buds_core::types::hex(payload_of(&p)));
                *unknown.entry((dir, cmd_of(&p))).or_default() += 1;
            }
        }
    }
    for ((dir, cmd), n) in unknown { eprintln!("unknown {dir} 0x{cmd:04X}: {n}"); }
}
