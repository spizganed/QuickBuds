//! The OPPO driver as the Android app sees it: UI commands from JSON, the state as JSON, and the
//! [`BudsDriver`] interface (`protocol/RustDriver.kt`).

use std::any::Any;

use serde_json::{json, Map, Value};

use crate::cmd;
use crate::driver::{unhex, Brand, BudsDriver, Effect};
use crate::model::{Common, Wear};
use crate::oppo::driver::{Cmd, Driver, EqSaved, Status};
use crate::types::{Preset, EQ_RANGE};

/// One preset as JSON: `id`, `name`, `freqs`, `gains`, `selected`, `tag`. A new preset has no `tag`: it gets [`EQ_RANGE`].
fn preset(p: &Value) -> Preset {
    let nums = |x: &Value| x.as_array().map(|a| a.iter().filter_map(Value::as_i64).collect::<Vec<_>>()).unwrap_or_default();
    let tag = nums(&p["tag"]);
    Preset {
        id: p["id"].as_u64().unwrap_or(0) as u8,
        name: p["name"].as_str().unwrap_or("").into(),
        freqs: nums(&p["freqs"]).into_iter().map(|f| f as u16).collect(),
        gains: nums(&p["gains"]).into_iter().map(|g| g as i8).collect(),
        selected: p["selected"].as_bool().unwrap_or(false),
        tag: if let [min, max] = tag[..] { [min as u8, max as u8] } else { EQ_RANGE },
    }
}


/// The app's EQ state as JSON: `current`, `bass`, `custom` (`id`, `name`, `freqs`, `gains`, `selected`, `tag`).
pub fn eq_saved(text: &str) -> Option<EqSaved> {
    let v: Value = serde_json::from_str(text).ok()?;
    let nums = |x: &Value| x.as_array().map(|a| a.iter().filter_map(Value::as_i64).collect::<Vec<_>>()).unwrap_or_default();
    let custom = v["custom"].as_array()?.iter().map(|p| {
        let tag = nums(&p["tag"]);
        Preset {
            id: p["id"].as_u64().unwrap_or(0) as u8,
            name: p["name"].as_str().unwrap_or("").into(),
            freqs: nums(&p["freqs"]).into_iter().map(|f| f as u16).collect(),
            gains: nums(&p["gains"]).into_iter().map(|g| g as i8).collect(),
            selected: p["selected"].as_bool().unwrap_or(false),
            tag: [tag.first().copied().unwrap_or(0) as u8, tag.get(1).copied().unwrap_or(0) as u8],
        }
    }).collect();
    Some(EqSaved { current: v["current"].as_u64().map(|c| c as u8), bass_level: v["bass"].as_i64().map(|b| b as i8), custom })
}

fn mac(m: &[u8; 6]) -> String { m.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":") }

fn mac_bytes(t: &str) -> Option<[u8; 6]> { unhex(t).try_into().ok() }

/// The driver's state as JSON. Shared state (`core/src/model.rs`): `connected`, `battery` (left, right, case; -1
/// unknown), `wear` (`ear`, `out`, `case`, `?`), `noise`, `lowLatency`, `features`. OPPO state: `eq`, `eqCustom`
/// (`id:name:gains`), `eqCustomRead` (the buds answered the preset list), `bass`, `switches` (`0x810D` values by id), `tap` (level, default), `alert`, `devices`
/// (`mac|name|connected|this`), `preferred`, `firmware`, `spatialType`, `gameSound`, `gameSounds`, `smart`, `head`,
/// `codec`, `codecs`, `holdMasks` (type to mask), `keyfn` (`dev:button:act:fn`), `fit` (left, right), `pnc`
/// (kind, value), `busy`, `keyfnPending` (gesture writes not read back yet). For the model test: `writeNaks`, `keyfnReads` (counts), `findAck` (status, count).
pub fn state(d: &Driver) -> Value {
    let c = d.common();
    let s = d.snapshot();
    let wear = |w: Wear| match w { Wear::InEar => "ear", Wear::Out => "out", Wear::InCase => "case", Wear::Unknown => "?" };
    let custom: Vec<String> = s.eq_custom.iter().map(|p| format!("{}:{}:{}", p.id, p.name,
        p.gains.iter().map(|g| g.to_string()).collect::<Vec<_>>().join(","))).collect();
    let switches: Map<String, Value> = s.features.iter().map(|&(id, v)| (id.to_string(), v.into())).collect();
    let masks: Map<String, Value> = s.hold_masks.iter().map(|&(t, m)| (t.to_string(), m.into())).collect();
    let devices: Vec<String> = s.devices.iter()
        .map(|d| format!("{}|{}|{}|{}", mac(&d.mac), d.name, d.connected, d.this_device)).collect();
    let keyfn: Option<Vec<String>> = s.keyfn.as_ref()
        .map(|t| t.iter().map(|e| format!("{}:{}:{}:{}", e[0], e[1], e[2], e[3])).collect());
    json!({
        "connected": c.connected,
        "battery": c.battery.map(|b| b.map_or(-1, |l| l.value as i32)),
        "wear": c.wear.map(wear),
        "noise": c.noise,
        "lowLatency": c.low_latency,
        "features": c.features,
        "eq": s.eq_current,
        "eqCustom": custom,
        "eqCustomRead": s.eq_custom_read,
        "bass": s.bass_level,
        // Null until the first `0x810D` reply of the link: an empty map would erase the phone's saved reply.
        "switches": if s.features_read { Value::Object(switches) } else { Value::Null },
        "tap": s.tap_level.map(|(l, d)| [l, d]),
        "alert": s.alert_volume,
        "volumeEnhancer": s.volume_enhancer,
        "devices": devices,
        "preferred": s.preferred.as_ref().map(mac),
        "firmware": s.firmware,
        "spatialType": s.spatial_type,
        "gameSound": s.game_sound.as_ref().map(|g| g.0),
        "gameSounds": s.game_sound.as_ref().map(|g| g.1.clone()).unwrap_or_default(),
        "smart": s.smart_level,
        "head": s.head_motion,
        "codec": s.codec,
        "codecs": s.codecs,
        "holdMasks": masks,
        "keyfn": keyfn,
        "fit": (s.fit.2 > 0).then_some([s.fit.0, s.fit.1]),
        "pnc": (s.pnc.2 > 0).then_some([s.pnc.0, s.pnc.1]),
        "busy": s.busy,
        "status": match s.status { Status::Off => 0, Status::Connecting => 1, Status::On => 2 },
        "charging": s.battery.map(|b| b.is_some_and(|x| x.1)),
        "wearRaw": s.wear.map(|w| w.map_or(-1, i32::from)),
        "anc": s.anc,
        "ancPending": s.anc_pending,
        "ancRefused": s.anc_refused,
        "writeNaks": s.write_naks,
        "keyfnReads": s.keyfn_reads,
        "keyfnPending": s.keyfn_pending,
        "findAck": (s.find_ack.1 > 0).then_some([u32::from(s.find_ack.0), s.find_ack.1]),
        "offered": s.offered,
        "caps": s.caps.0,
        "model": s.model.and_then(|m| m["id"].as_str()),
        "bassOn": s.bass_on,
        "bassBands": s.bass_bands,
        "eqPresets": s.eq_custom.iter().map(|p| json!({ "id": p.id, "name": p.name, "freqs": p.freqs, "gains": p.gains,
            "selected": p.selected, "tag": p.tag })).collect::<Vec<_>>(),
        "notice": s.notice.map(|n| json!({ "key": n.key, "kind": n.kind.name(), "seq": n.seq })),
    })
}


/// A UI command from JSON: `{"c": <name>, ...}`. None for an unknown name or a missing field.
pub fn command(v: &Value) -> Option<Cmd> {
    let u = |k: &str| v[k].as_u64().map(|x| x as u8);
    let b = |k: &str| v[k].as_bool();
    Some(match v["c"].as_str()? {
        "anc" => Cmd::Anc(v["mode"].as_str()?.into()),
        "lowLatency" => Cmd::LowLatency(b("on")?),
        "eqBuiltIn" => Cmd::EqBuiltIn(u("id")?),
        "eqSave" => Cmd::EqSave(preset(&v["preset"])),
        "eqCreate" => Cmd::EqCreate(preset(&v["preset"])),
        "eqDelete" => Cmd::EqDelete(preset(&v["preset"])),
        "bassWave" => Cmd::BassWave(b("on")?),
        "bassLevel" => Cmd::BassLevel(v["level"].as_i64()? as i8, u("band")?),
        "features" => Cmd::Features(v["list"].as_array()?.iter()
            .filter_map(|x| Some((x[0].as_u64()? as u8, x[1].as_bool()?))).collect()),
        "find" => Cmd::Find(b("on")?),
        "modelPicked" => Cmd::ModelPicked,
        "earbudReads" => Cmd::EarbudReads,
        "alertVolume" => Cmd::AlertVolume(u("level")?),
        "tapLevel" => Cmd::TapLevel(u("level")?),
        "gameSoundType" => Cmd::GameSoundType(u("type")?),
        "gameEq" => Cmd::GameEq(b("on")?),
        "spatialType" => Cmd::SpatialType(u("type")?),
        "codec" => Cmd::Codec(u("codec")?, b("hires")?),
        "hires" => Cmd::Hires { on: b("on")?, drop_spatial: b("dropSpatial")? },
        "headMotion" => Cmd::HeadMotion(u("type")?),
        "fitTest" => Cmd::FitTest(b("on")?),
        "pncQuery" => Cmd::PncQuery,
        "pnc" => Cmd::Pnc(u("action")?),
        "statusRead" => Cmd::StatusRead,
        "dual" => Cmd::Dual(b("on")?),
        "dualReads" => Cmd::DualReads(b("preferred")?),
        "deviceAct" => Cmd::DeviceAct(mac_bytes(v["mac"].as_str()?)?, match v["act"].as_str()? {
            "connect" => crate::cmd::DeviceAct::Connect,
            "disconnect" => crate::cmd::DeviceAct::Disconnect,
            "forget" => crate::cmd::DeviceAct::Forget,
            _ => return None,
        }),
        "preferred" => Cmd::Preferred(match v["mac"].as_str() { Some(m) => Some(mac_bytes(m)?), None => None }),
        "controlsReads" => Cmd::ControlsReads(v["types"].as_array()?.iter().filter_map(|t| t.as_u64().map(|t| t as u8)).collect()),
        "gesture" => Cmd::Gesture(u("dev")?, u("act")?, u("fn")?),
        "gestures" => Cmd::Gestures(v["list"].as_array()?.iter()
            .map(|g| { let n = |i: usize| g[i].as_u64().and_then(|x| u8::try_from(x).ok()); Some([n(0)?, n(1)?, n(2)?]) }).collect::<Option<_>>()?),
        "holdModes" => Cmd::HoldModes(v["mask"].as_u64()? as u32, u("type")?),
        "onCall" => Cmd::OnCall(u("button")?, u("act")?, u("fn")?),
        "golden" => Cmd::Hearing(v["ops"].as_array()?.iter().map(golden_op).collect::<Option<Vec<_>>>()?.concat()),
        "batteryRead" => Cmd::BatteryRead,
        "gameEqState" => Cmd::GameEqState(b("inGame")?),
        "volumeEnhancer" => Cmd::VolumeEnhancer(b("on")?),
        "codecRead" => Cmd::CodecRead,
        "preferredRead" => Cmd::PreferredRead,
        _ => return None,
    })
}

/// One Golden Sound step of the `golden` command (OPPO-PROTOCOL.md section 20), as the frames it sends.
/// `values`: the 12 hearing values; `scan`: ear-scan data in hex.
fn golden_op(o: &Value) -> Option<Vec<cmd::Frame>> {
    let id = || o["id"].as_u64().map(|x| x as u32);
    let values = || -> Option<[i8; 12]> {
        o["values"].as_array()?.iter().map(|x| x.as_i64().map(|v| v as i8)).collect::<Option<Vec<_>>>()?.try_into().ok()
    };
    let scan = || unhex(o["scan"].as_str().unwrap_or(""));
    Some(match o["op"].as_str()? {
        "readActive" => vec![cmd::golden_record_read(), cmd::golden_scan_read()],
        "earScan" => vec![cmd::ear_scan(o["on"].as_bool()?, id()?)],
        "hearingTest" => vec![cmd::hearing_test(o["on"].as_bool()?)],
        "tone" => vec![cmd::tone_stop(), cmd::tone(o["side"].as_u64()? as u8, o["freq"].as_u64()? as u8, o["value"].as_i64()? as i8)],
        "toneStop" => vec![cmd::tone_stop()],
        "filter" => vec![cmd::golden_filter(id()?, &values()?)],
        "scanFilter" => vec![cmd::golden_scan_filter(id()?, &scan())],
        "apply" => cmd::golden_apply(id()?, o["name"].as_str()?, &values()?, &scan(), o["desc"].as_u64().unwrap_or(0) as u8),
        _ => return None,
    })
}

impl BudsDriver for Driver {
    fn brand(&self) -> Brand { Brand::Oppo }
    fn connected(&mut self, now: u64, name: String) -> Vec<Effect> { Driver::connected(self, now, name) }
    fn on_bytes(&mut self, now: u64, unix: u32, data: &[u8]) -> Vec<Effect> { Driver::on_bytes(self, now, unix, data) }
    fn command(&mut self, now: u64, c: &Value) -> Option<Vec<Effect>> { Some(Driver::command(self, now, command(c)?)) }
    fn tick(&mut self, now: u64) -> Vec<Effect> { Driver::tick(self, now) }
    fn disconnected(&mut self, now: u64) -> Vec<Effect> { Driver::disconnected(self, now) }
    fn next_wake(&self) -> Option<u64> { Driver::next_wake(self) }
    fn common(&self) -> Common { Driver::common(self) }
    fn app_state(&self) -> Value { state(self) }
    fn case_stand_in(&mut self, now: u64, level: u8, charging: bool) -> Vec<Effect> { Driver::case_stand_in(self, now, level, charging) }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_command_shape() {
        let ok = |t: &str| command(&serde_json::from_str(t).unwrap()).is_some();
        assert!(ok(r#"{"c":"anc","mode":"ANC-Max"}"#));
        assert!(ok(r#"{"c":"features","list":[[17,true],[12,false]]}"#));
        assert!(ok(r#"{"c":"preferred","mac":null}"#));
        assert!(ok(r#"{"c":"deviceAct","mac":"AA:BB:CC:DD:EE:FF","act":"forget"}"#));
        assert!(ok(r#"{"c":"golden","ops":[{"op":"hearingTest","on":true}]}"#));
        assert!(ok(r#"{"c":"gameEqState","inGame":true}"#));
        assert!(ok(r#"{"c":"volumeEnhancer","on":false}"#));
        assert!(ok(r#"{"c":"codecRead"}"#));
        assert!(ok(r#"{"c":"preferredRead"}"#));
        assert!(!ok(r#"{"c":"golden","ops":[{"op":"nope"}]}"#));
        assert!(ok(r#"{"c":"eqSave","preset":{"id":1,"name":"A","freqs":[100],"gains":[2],"tag":[250,6]}}"#));
        assert!(!ok(r#"{"c":"anc"}"#));
        assert!(!ok(r#"{"c":"nope"}"#));
    }

    #[test]
    fn a_new_preset_gets_the_gain_range() {
        // The Android create command has no `tag`; the frame is the one realme Link sends (Air 5 capture).
        let v = serde_json::json!({ "c": "eqCreate", "preset": { "id": 0, "name": "Custom1", "freqs": [62], "gains": [0] } });
        let Some(Cmd::EqCreate(p)) = command(&v) else { panic!("no create") };
        assert_eq!(p.encode(crate::types::EQ_CREATE)[..5], [0x01, 0xFA, 0x06, 0x00, 0x07]);
    }

    fn golden(ops: &str) -> Vec<(u16, Vec<u8>)> {
        match command(&serde_json::from_str(&format!(r#"{{"c":"golden","ops":{ops}}}"#)).unwrap()) {
            Some(Cmd::Hearing(f)) => f,
            _ => panic!("no golden frames"),
        }
    }

    /// The same payloads as the former Kotlin builders (OPPO-PROTOCOL.md section 20).
    #[test]
    fn golden_ops_build_the_section_20_frames() {
        assert_eq!(golden(r#"[{"op":"earScan","on":true,"id":258}]"#), vec![(0x040D, vec![4, 1, 0, 0, 1, 2])]);
        assert_eq!(golden(r#"[{"op":"hearingTest","on":false}]"#), vec![(0x040D, vec![2, 0])]);
        assert_eq!(golden(r#"[{"op":"tone","side":2,"freq":3,"value":-5}]"#), vec![(0x040E, vec![4]), (0x040E, vec![3, 1, 2, 3, 0xFB])]);
        assert_eq!(golden(r#"[{"op":"readActive"}]"#), vec![(0x0115, vec![]), (0x011E, vec![])]);
        assert_eq!(golden(r#"[{"op":"scanFilter","id":1,"scan":"0A0B"}]"#), vec![(0x011F, vec![2, 0, 0x0A, 0x0B, 0, 0, 0, 1])]);
        let values = "[1,2,3,4,5,6,7,8,9,10,11,12]";
        let f = golden(&format!(r#"[{{"op":"filter","id":1,"values":{values}}}]"#));
        assert_eq!(f[0].1[..7], [0x0C, 1, 1, 1, 1, 2, 2]);
        assert_eq!(f[0].1[34..], [2, 6, 12, 0, 0, 0, 1]);
        let a = golden(&format!(r#"[{{"op":"apply","id":1,"name":"A","values":{values},"scan":"0A","desc":7}}]"#));
        assert_eq!(a.iter().map(|x| x.0).collect::<Vec<_>>(), [0x0411, 0x040E, 0x0415, 0x0403]);
        assert_eq!(a[0].1, [1, 1, 1, 0, 7]);
        assert_eq!(a[2].1, [3, 1, 0, 0x0A, 0, 0, 0, 1]);
        assert_eq!(a[3].1, [0x0B, 1]);
    }
}
