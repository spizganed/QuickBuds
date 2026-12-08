//! The Samsung driver as the Android app sees it: UI commands from JSON, the state as JSON, and the
//! [`BudsDriver`] interface (`protocol/RustDriver.kt`).

use std::any::Any;

use serde_json::{json, Value};

use crate::driver::{Brand, BudsDriver, Effect};
use crate::model::Common;
use crate::samsung::driver::{Cmd, Driver, NOISE_ANC};

/// The app's name for plain noise cancelling (`AncModes.kt`), as the Soundcore driver gives it.
const APP_ANC: &str = "ANC-Medium";

/// A UI command for the Samsung driver. `anc` and `lowLatency` are the app's shared commands; `eq` takes a preset
/// number (0 off, 1 to 5); `find` rings the buds or stops the ring.
pub fn command(v: &Value) -> Option<Cmd> {
    Some(match v["c"].as_str()? {
        "anc" => Cmd::Anc(v["mode"].as_str()?.into()),
        "lowLatency" => Cmd::LowLatency(v["on"].as_bool()?),
        "eq" => Cmd::Eq(u8::try_from(v["preset"].as_u64()?).ok()?),
        "find" => Cmd::Find(v["on"].as_bool()?),
        _ => return None,
    })
}

/// The Samsung state: the shared state, with battery levels as a percent for the app's rings. `ss` holds the
/// driver's own state (`Driver::state_json`).
pub fn state(d: &Driver) -> Value {
    let c = d.common();
    json!({
        "brand": "samsung",
        "status": if c.connected { 2 } else { 0 },
        "battery": c.battery.map(|b| b.map_or(-1, |l| (l.value as i32 * 100) / l.max.max(1) as i32)),
        "charging": c.battery.map(|b| b.is_some_and(|l| l.charging)),
        "anc": c.noise.map(|n| if n == NOISE_ANC { APP_ANC.into() } else { n }),
        "ancPending": c.noise_pending.map(|n| if n == NOISE_ANC { APP_ANC.into() } else { n }),
        "noiseModes": c.noise_modes,
        "lowLatency": c.low_latency,
        "features": c.features,
        "model": c.model_id,
        "ss": d.state_json(),
    })
}

impl BudsDriver for Driver {
    fn brand(&self) -> Brand { Brand::Samsung }
    fn connected(&mut self, now: u64, name: String) -> Vec<Effect> { Driver::connected(self, now, name) }
    fn on_bytes(&mut self, now: u64, _unix: u32, data: &[u8]) -> Vec<Effect> { Driver::on_bytes(self, now, data) }
    fn command(&mut self, now: u64, c: &Value) -> Option<Vec<Effect>> { Some(Driver::command(self, now, command(c)?)) }
    fn tick(&mut self, now: u64) -> Vec<Effect> { Driver::tick(self, now) }
    fn disconnected(&mut self, now: u64) -> Vec<Effect> { Driver::disconnected(self, now) }
    fn next_wake(&self) -> Option<u64> { Driver::next_wake(self) }
    fn common(&self) -> Common { Driver::common(self) }
    fn app_state(&self) -> Value { state(self) }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::samsung::msg::tests::PRO_REV10;

    #[test]
    fn json_commands() {
        assert!(matches!(command(&json!({"c": "anc", "mode": "ANC-Medium"})), Some(Cmd::Anc(m)) if m == "ANC-Medium"));
        assert!(matches!(command(&json!({"c": "lowLatency", "on": true})), Some(Cmd::LowLatency(true))));
        assert!(matches!(command(&json!({"c": "eq", "preset": 3})), Some(Cmd::Eq(3))));
        assert!(matches!(command(&json!({"c": "find", "on": false})), Some(Cmd::Find(false))));
        assert!(command(&json!({"c": "eq"})).is_none());
        assert!(command(&json!({"c": "eq", "preset": 300})).is_none());
        assert!(command(&json!({"c": "hires", "on": true})).is_none());
    }

    #[test]
    fn app_state_has_the_brand_and_its_own_state() {
        let mut d = Brand::Samsung.driver();
        d.connected(0, "Galaxy Buds Pro (1234)".into());
        d.on_bytes(0, 0, &crate::driver::unhex(PRO_REV10));
        let s = d.app_state();
        assert_eq!(s["brand"], "samsung");
        assert_eq!(s["status"], 2);
        assert_eq!(s["battery"], json!([89, 94, 100]));
        assert_eq!(s["anc"], "Off");
        assert_eq!(s["noiseModes"], json!(["Off", "Transparency", "ANC"]));
        assert_eq!(s["model"], "SM-R190");
        assert_eq!(s["ss"]["eq"], 1);
        assert_eq!(s["ss"]["ambientVolume"], 2);
        // "anc" with the app's ANC name picks ANC on the wire.
        let e = d.command(0, &json!({"c": "anc", "mode": "ANC-Medium"})).unwrap();
        assert!(e.iter().any(|e| matches!(e, Effect::Send(b) if b[3] == 0x78 && b[4] == 1)));
        assert!(d.command(0, &json!({"c": "nope"})).is_none());
    }
}
