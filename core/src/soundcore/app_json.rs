//! The Soundcore driver as the Android app sees it: UI commands from JSON, the state as JSON, and the
//! [`BudsDriver`] interface (`protocol/RustDriver.kt`).

use std::any::Any;

use serde_json::{json, Value};

use crate::driver::{Brand, BudsDriver, Effect};
use crate::model::Common;
use crate::soundcore::driver::{Cmd, Driver, NOISE_ANC};

/// The app's name for plain noise cancelling: the one ANC level a model without levels gets (`AncModes.kt`).
/// The Soundcore strength is a setting of its own (`ancLevel`).
const APP_ANC: &str = "ANC-Medium";

/// A UI command for the Soundcore driver. The app's shared commands (`anc`, `lowLatency`, `hires`, `dual`) map to
/// Soundcore settings; `sc` sets one setting by its `state_json` key, `scResetButtons`, `scRead` and `scDevice` are
/// Soundcore only.
pub fn command(v: &Value) -> Option<Cmd> {
    let on = |k: &str| v[k].as_bool().map(Value::Bool);
    Some(match v["c"].as_str()? {
        "anc" => {
            let m = v["mode"].as_str()?;
            Cmd::Anc(if m.starts_with("ANC") { NOISE_ANC.into() } else { m.into() })
        }
        "lowLatency" => Cmd::Set("gaming".into(), on("on")?),
        "hires" => Cmd::Set("ldac".into(), on("on")?),
        "dual" => Cmd::Set("dual".into(), on("on")?),
        "sc" => Cmd::Set(v["k"].as_str()?.into(), v["v"].clone()),
        "scResetButtons" => Cmd::ResetButtons,
        "scRead" => Cmd::ReadState,
        "scDevice" => Cmd::Device(v["a"].as_str()?.into(), v["mac"].as_str()?.into()),
        "model" => Cmd::Model(v["id"].as_str().map(Into::into)),
        _ => return None,
    })
}

/// The Soundcore state: the shared state, with battery levels as a percent for the app's rings. `sc` holds every
/// Soundcore setting (`soundcore::driver::Driver::state_json`).
pub fn state(d: &Driver) -> Value {
    let c = d.common();
    json!({
        "brand": "soundcore",
        "status": if c.connected { 2 } else { 0 },
        "battery": c.battery.map(|b| b.map_or(-1, |l| (l.value as i32 * 100) / l.max.max(1) as i32)),
        "charging": c.battery.map(|b| b.is_some_and(|l| l.charging)),
        "anc": c.noise.map(|n| if n == NOISE_ANC { APP_ANC.into() } else { n }),
        "ancPending": c.noise_pending.map(|n| if n == NOISE_ANC { APP_ANC.into() } else { n }),
        "noiseModes": c.noise_modes,
        "lowLatency": c.low_latency,
        "features": c.features,
        "model": c.model_id,
        "firmware": d.firmware.first(),
        "sc": d.state_json(),
        // Counts the state packets: the model test waits for one after a write.
        "scReads": d.state_reads,
    })
}

impl BudsDriver for Driver {
    fn brand(&self) -> Brand { Brand::Soundcore }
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
