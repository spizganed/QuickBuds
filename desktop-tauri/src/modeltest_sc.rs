//! Test my earbuds on Soundcore buds: the settings the driver's state lists (docs/SOUNDCORE-PROTOCOL.md section 8) as
//! test steps, with the phone's keys (`ModelTestActivity.soundcoreProbes`, `ModelTestRestore.soundcoreIo`). No link here.

use serde_json::{json, Value};

/// One step: its key in the report, its name there, its title on the page, and its values, or why it does not run.
pub struct Step { pub key: String, pub english: &'static str, pub title: String, pub options: Result<Vec<Value>, &'static str> }

/// (state key, title) of the one-byte switches and choices: the phone's `SoundcoreSettingsActivity` lists.
const TITLES: &[(&str, &str)] = &[
    ("touchTone", "sc_touch_tone_title"), ("wearingTone", "sc_wearing_tone_title"), ("lowBattery", "sc_low_battery_title"),
    ("voicePrompt", "sc_voice_prompt_title"), ("ambientPrompt", "sc_ambient_prompt_title"), ("wearDetection", "row_wear_title"),
    ("autoPlay", "sc_auto_play_title"), ("leak", "sc_leak_title"), ("surround", "sc_surround_title"), ("dolby", "sc_dolby_title"),
    ("sideTone", "sc_side_tone_title"), ("touchLock", "sc_touch_lock_title"), ("buttonsOff", "sc_controls_on_title"),
    ("tapOff", "sc_controls_on_title"), ("heyAnka", "sc_hey_anka_title"), ("sleepAnc", "sc_sleep_anc_title"),
    ("incomingCalls", "sc_incoming_calls_title"), ("autoSwitchAsleep", "sc_auto_switch_title"),
    ("autoOffPrompt", "sc_auto_off_prompt_title"), ("listeningModePrompt", "sc_mode_prompt_title"),
    ("pressSensitivity", "sc_press_title"), ("volumeBalance", "sc_balance_title"), ("caseLanguage", "sc_case_language_title"),
];

fn list<'a>(s: &'a Value, name: &str) -> impl Iterator<Item = &'a Value> { s[name].as_array().into_iter().flatten() }
fn by_key<'a>(s: &'a Value, name: &str, key: &str) -> Option<&'a Value> { list(s, name).find(|x| x["key"] == key) }

/// The buds have the feature `key` of the test's feature list.
pub fn has(s: &Value, key: &str) -> bool {
    match key {
        "battery" => true,
        "anc" => by_key(s, "modes", "noise").is_some(),
        "game" => s.get("gaming").is_some(),
        "hires" => s.get("ldac").is_some(),
        "eq" => s.get("eqPresets").is_some(),
        "dual" => s.get("dual").is_some(),
        "gestures" => s.get("buttons").is_some(),
        "wear" => by_key(s, "switches", "wearDetection").is_some(),
        _ => false,
    }
}

pub fn steps(s: &Value, tr: impl Fn(&str) -> String) -> Vec<Step> {
    let mut out = vec![];
    let on_off = || Ok(vec![json!(false), json!(true)]);
    let mut add = |key: String, english: &'static str, title: &str, options| out.push(Step { key, english, title: tr(title), options });
    if let Some(m) = by_key(s, "modes", "noise") { add("anc".into(), "Noise control", "anc_section", Ok(list(m, "values").cloned().collect())); }
    if has(s, "eq") {
        let ids: Vec<Value> = list(s, "eqPresets").map(|p| p["id"].clone()).collect();
        // A preset write also changes the custom curve and the HearID block: neither comes back with a preset id.
        let options = if !ids.contains(&s["eqPreset"]) { Err("a custom curve is on") } else if s["hearId"]["on"] == true { Err("HearID is on") } else { Ok(ids) };
        add("eq".into(), "Equalizer", "row_eq_title", options);
    }
    if has(s, "game") { add("game".into(), "Low latency", "row_game_title", on_off()); }
    if has(s, "hires") { add("hires".into(), "High-quality audio", "row_hires_title", Err("the earbuds restart")); }
    if has(s, "dual") {
        let others = list(s, "devices").filter(|d| d["connected"] == true).count() > 1;
        add("dual".into(), "Dual connection", "dual_title", if others { Err("another device is connected") } else { on_off() });
    }
    // One press with an action: on or off can change the other earbud too.
    let half = s["buttonsHalf"].as_str();
    let slot = |b: &Value| half.filter(|h| b.get(*h).is_some()).unwrap_or("action").to_string();
    if let Some(b) = list(s, "buttons").find(|b| !b[slot(b).as_str()].is_null() && list(b, "actions").count() > 1) {
        let h = Some(slot(b)).filter(|h| h != "action").unwrap_or_default();
        let key = format!("gesture_{}:{}:{}:{h}", b["group"].as_str().unwrap_or(""), b["press"].as_str().unwrap_or(""), b["side"]);
        add(key, "Gestures", "gesture_title", Ok(list(b, "actions").map(|a| a["id"].clone()).collect()));
    }
    // Not here: Personalized ANC (it needs a test) and the listening modes (they move the buds off Bluetooth).
    for &(key, title) in TITLES {
        if by_key(s, "switches", key).is_some() { add(format!("sc_{key}"), key, title, on_off()); }
        else if let Some(c) = by_key(s, "choices", key) { add(format!("sc_{key}"), key, title, Ok(list(c, "values").cloned().collect())); }
    }
    // The driver refuses a value the model does not list: such a value could not go back.
    for x in &mut out {
        let known = |o: &Vec<Value>| read(s, &x.key).is_some_and(|v| o.contains(&v));
        if x.options.as_ref().is_ok_and(|o| !known(o)) { x.options = Err("the value now is not on the model's list"); }
    }
    out
}

/// The value of the step `key` in the state.
pub fn read(s: &Value, key: &str) -> Option<Value> {
    let v = if let Some(k) = key.strip_prefix("sc_") {
        by_key(s, "switches", k).map(|x| &x["on"]).or_else(|| by_key(s, "choices", k).map(|x| &x["value"]))?
    } else if let Some(k) = key.strip_prefix("gesture_") {
        let f: Vec<&str> = k.split(':').collect();
        let [group, press, side, half] = f[..] else { return None };
        let b = list(s, "buttons").find(|b| b["group"] == group && b["press"] == press && b["side"].to_string() == side)?;
        &b[if half.is_empty() { "action" } else { half }]
    } else {
        &s[match key { "anc" => "noise", "eq" => "eqPreset", "game" => "gaming", "dual" => "dual", _ => return None }]
    };
    (!v.is_null()).then(|| v.clone())
}

/// The core command that sets the step `key` to `v`.
pub fn write(key: &str, v: &Value) -> Value {
    let (k, v) = if let Some(k) = key.strip_prefix("sc_") { (k, v.clone()) }
        else if let Some(g) = key.strip_prefix("gesture_") {
            let f: Vec<&str> = g.split(':').collect();
            let mut b = json!({ "group": f.first(), "press": f.get(1), "side": f.get(2).and_then(|s| s.parse::<u8>().ok()), "action": v });
            if let Some(h) = f.get(3).filter(|h| !h.is_empty()) { b["half"] = json!(h); }
            ("button", b)
        }
        else { match key { "anc" => ("noise", v.clone()), "eq" => ("eq", json!({ "preset": v })), "game" => ("gaming", v.clone()), k => (k, v.clone()) } };
    json!({ "c": "sc", "k": k, "v": v })
}

#[cfg(test)]
mod tests {
    use super::*;
    use buds_core::soundcore::demo::FAKERS;

    /// Every recorded model: each step has a value now, its commands reach the driver, and the first value comes back.
    #[test]
    fn every_step_of_every_model_reads_writes_and_restores() {
        let mut keys = std::collections::BTreeSet::new();
        let mut unnamed = 0;
        for (id, name, hex) in FAKERS {
            let body: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap()).collect();
            let mut d = buds_core::driver::Brand::Soundcore.driver();
            d.connected(0, name.to_string());
            d.on_bytes(0, 0, &buds_core::soundcore::packet::encode_in([0x01, 0x01], &body));
            let state = |d: &dyn buds_core::driver::BudsDriver| d.app_state()["sc"].clone();
            let all = steps(&state(d.as_ref()), |k| k.to_string());
            // The recorded packet of four models does not name them.
            if all.is_empty() { unnamed += 1; assert_eq!(state(d.as_ref()), json!({}), "{id}: no step"); }
            for s in all {
                let Ok(options) = s.options else { continue };
                let first = read(&state(d.as_ref()), &s.key).unwrap_or_else(|| panic!("{id} {}: no value", s.key));
                let Some(other) = options.iter().find(|o| **o != first) else { continue };
                // The noise modes wait for the buds' own report; every other write shows in the driver's copy.
                for v in [other, &first] {
                    let fx = d.command(1, &write(&s.key, v)).expect("a known command");
                    let sent = fx.iter().any(|e| matches!(e, buds_core::driver::Effect::Send(_)));
                    assert!(sent, "{id} {}: {v} sent nothing", s.key);
                    if s.key != "anc" { assert_eq!(read(&state(d.as_ref()), &s.key).as_ref(), Some(v), "{id} {}", s.key); }
                }
                keys.insert(s.key.split(':').next().unwrap().to_string());
            }
        }
        assert_eq!(unnamed, 4);
        for k in ["anc", "eq", "game", "dual", "gesture_buttons", "sc_touchTone", "sc_wearDetection"] { assert!(keys.contains(k), "no model tests {k}: {keys:?}"); }
    }

    #[test]
    fn a_custom_curve_is_left_alone() {
        let s = json!({ "eqPreset": 0xFEFE, "eqPresets": [{ "id": 0 }, { "id": 1 }] });
        assert_eq!(steps(&s, |k| k.into())[0].options.as_ref().unwrap_err(), &"a custom curve is on");
    }
}
