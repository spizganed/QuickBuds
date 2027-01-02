//! The JNI bridge for the Android app (`protocol/RustDriver.kt`): the core drives every link. The app gives the
//! driver the bytes and the UI commands; the driver gives back effects and its state as JSON.
//! Each call catches a panic, so a core bug shows as a log line, never as a crash.

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;

use buds_core::driver::{effects_json, Brand, BudsDriver};
use buds_core::modeltest::Engine;
use buds_core::oppo::app_json::eq_saved;
use buds_core::oppo::driver::{Driver, Settings};
use jni::objects::{JByteArray, JObject, JString};
use jni::sys::{jboolean, jint, jlong, jstring};
use jni::JNIEnv;
use serde_json::Value;

fn text(env: &mut JNIEnv, s: &JString) -> Option<String> {
    if s.is_null() { return None; }
    env.get_string(s).ok().map(Into::into)
}

fn out(env: &mut JNIEnv, s: Option<String>) -> jstring {
    match s.and_then(|s| env.new_string(s).ok()) {
        Some(s) => s.into_raw(),
        None => std::ptr::null_mut(),
    }
}

/// One driver handle: a driver for each brand, kept across links, and the brand of the current link
/// (`nativeBrand`).
struct Link {
    brand: Brand,
    drivers: HashMap<Brand, Box<dyn BudsDriver>>,
}

impl Link {
    fn active(&mut self) -> &mut dyn BudsDriver {
        self.drivers.entry(self.brand).or_insert_with(|| self.brand.driver()).as_mut()
    }
}

fn link<R>(h: jlong, f: impl FnOnce(&mut Link) -> R) -> Option<R> {
    if h == 0 { return None; }
    // SAFETY: `h` comes from `RustDriver.nativeNew`. `nativeFree` runs on the driver thread after every other
    // call, and `RustDriver` passes 0 from then on.
    let m = unsafe { &*(h as *const Mutex<Link>) };
    catch_unwind(AssertUnwindSafe(|| f(&mut m.lock().unwrap_or_else(|e| e.into_inner())))).ok()
}

/// The effects of the current link's driver as JSON.
fn act(h: jlong, f: impl FnOnce(&mut dyn BudsDriver) -> Vec<buds_core::driver::Effect>) -> Option<String> {
    link(h, |l| effects_json(f(l.active())))
}

#[no_mangle]
pub extern "system" fn Java_com_spizganed_quickbuds_protocol_RustDriver_nativeNew(_env: JNIEnv, _this: JObject) -> jlong {
    let l = Link { brand: Brand::Oppo, drivers: HashMap::new() };
    Box::into_raw(Box::new(Mutex::new(l))) as jlong
}

/// Frees the handle of `nativeNew`. The caller makes no call with it afterwards.
#[no_mangle]
pub extern "system" fn Java_com_spizganed_quickbuds_protocol_RustDriver_nativeFree(_env: JNIEnv, _this: JObject, h: jlong) {
    if h == 0 { return; }
    // SAFETY: `h` comes from `nativeNew` and is freed once (see `link`).
    let _ = catch_unwind(|| drop(unsafe { Box::from_raw(h as *mut Mutex<Link>) }));
}

/// The brand of the next link, by its id (`Brand::id`). An unknown id keeps the current brand. Call before
/// `nativeConnected`.
#[no_mangle]
pub extern "system" fn Java_com_spizganed_quickbuds_protocol_RustDriver_nativeBrand(mut env: JNIEnv, _this: JObject, h: jlong, brand: JString) {
    let brand = text(&mut env, &brand).and_then(|b| Brand::from_id(&b));
    link(h, |l| if let Some(b) = brand { l.brand = b });
}

/// UUIDs as one comma-separated text, in order.
fn uuids(t: &str) -> Vec<u128> { t.split(',').filter_map(buds_core::driver::parse_uuid).collect() }

/// The brand id of buds from the services they list (comma-separated) and their name; null when no brand
/// claims them (`Brand::detect`).
#[no_mangle]
pub extern "system" fn Java_com_spizganed_quickbuds_protocol_RustDriver_nativeDetect(
    mut env: JNIEnv, _this: JObject, offered: JString, name: JString,
) -> jstring {
    let offered = text(&mut env, &offered).unwrap_or_default();
    let name = text(&mut env, &name).unwrap_or_default();
    let id = catch_unwind(|| Brand::detect(&uuids(&offered), &name).map(|b| b.id().to_string())).ok().flatten();
    out(&mut env, id)
}

/// The services a connect to buds of `brand` tries, in order, comma-separated (`Brand::services`).
#[no_mangle]
pub extern "system" fn Java_com_spizganed_quickbuds_protocol_RustDriver_nativeServices(
    mut env: JNIEnv, _this: JObject, brand: JString, offered: JString,
) -> jstring {
    let brand = text(&mut env, &brand).and_then(|b| Brand::from_id(&b));
    let offered = text(&mut env, &offered).unwrap_or_default();
    let list = brand.and_then(|b| catch_unwind(|| b.services(&uuids(&offered))).ok())
        .map(|l| l.into_iter().map(buds_core::driver::uuid_text).collect::<Vec<_>>().join(","));
    out(&mut env, list)
}

/// The settings the OPPO driver reads; call before `nativeConnected` and after a change.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_spizganed_quickbuds_protocol_RustDriver_nativeSettings(
    mut env: JNIEnv, _this: JObject, h: jlong, product: JString, manual: JString,
    clear_battery: jboolean, phone_spatial: jboolean, case_level: jint, eq: JString,
) {
    let settings = Settings {
        product_id: text(&mut env, &product),
        model_manual: text(&mut env, &manual),
        clear_battery: clear_battery != 0,
        phone_spatial: phone_spatial != 0,
        case_level: u8::try_from(case_level).ok().filter(|&l| l > 0),
        eq_saved: text(&mut env, &eq).and_then(|t| eq_saved(&t)),
    };
    link(h, |l| {
        let d = l.drivers.entry(Brand::Oppo).or_insert_with(|| Brand::Oppo.driver());
        if let Some(d) = d.as_any_mut().downcast_mut::<Driver>() { d.set_settings(settings); }
    });
}

#[no_mangle]
pub extern "system" fn Java_com_spizganed_quickbuds_protocol_RustDriver_nativeConnected(
    mut env: JNIEnv, _this: JObject, h: jlong, now: jlong, name: JString,
) -> jstring {
    let name = text(&mut env, &name).unwrap_or_default();
    let e = act(h, |d| d.connected(now as u64, name));
    out(&mut env, e)
}

#[no_mangle]
pub extern "system" fn Java_com_spizganed_quickbuds_protocol_RustDriver_nativeBytes(
    mut env: JNIEnv, _this: JObject, h: jlong, now: jlong, unix: jlong, data: JByteArray,
) -> jstring {
    let Ok(bytes) = env.convert_byte_array(&data) else { return std::ptr::null_mut() };
    let e = act(h, |d| d.on_bytes(now as u64, unix as u32, &bytes));
    out(&mut env, e)
}

/// A UI command as JSON (`BudsDriver::command`). An unknown command, or one the brand lacks, returns null.
#[no_mangle]
pub extern "system" fn Java_com_spizganed_quickbuds_protocol_RustDriver_nativeCommand(
    mut env: JNIEnv, _this: JObject, h: jlong, now: jlong, json: JString,
) -> jstring {
    let Some(v) = text(&mut env, &json).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return std::ptr::null_mut() };
    let e = link(h, |l| l.active().command(now as u64, &v).map(effects_json)).flatten();
    out(&mut env, e)
}

#[no_mangle]
pub extern "system" fn Java_com_spizganed_quickbuds_protocol_RustDriver_nativeTick(
    mut env: JNIEnv, _this: JObject, h: jlong, now: jlong,
) -> jstring {
    let e = act(h, |d| d.tick(now as u64));
    out(&mut env, e)
}

#[no_mangle]
pub extern "system" fn Java_com_spizganed_quickbuds_protocol_RustDriver_nativeDisconnected(
    mut env: JNIEnv, _this: JObject, h: jlong, now: jlong,
) -> jstring {
    let e = act(h, |d| d.disconnected(now as u64));
    out(&mut env, e)
}

/// A case level from the BLE advertisement. Only a driver that asked for one uses it.
#[no_mangle]
pub extern "system" fn Java_com_spizganed_quickbuds_protocol_RustDriver_nativeCaseStandIn(
    mut env: JNIEnv, _this: JObject, h: jlong, now: jlong, level: jint, charging: jboolean,
) -> jstring {
    let Ok(level) = u8::try_from(level) else { return std::ptr::null_mut() };
    let e = act(h, |d| d.case_stand_in(now as u64, level, charging != 0));
    out(&mut env, e)
}

/// The time of the next `nativeTick`, or -1 for none.
#[no_mangle]
pub extern "system" fn Java_com_spizganed_quickbuds_protocol_RustDriver_nativeNextWake(_env: JNIEnv, _this: JObject, h: jlong) -> jlong {
    link(h, |l| l.active().next_wake().map_or(-1, |t| t as jlong)).unwrap_or(-1)
}

/// The state as JSON (`BudsDriver::app_state`).
#[no_mangle]
pub extern "system" fn Java_com_spizganed_quickbuds_protocol_RustDriver_nativeState(mut env: JNIEnv, _this: JObject, h: jlong) -> jstring {
    let st = link(h, |l| l.active().app_state().to_string());
    out(&mut env, st)
}

/// A step or a restore of the earbuds test (`buds_core::modeltest`). 0: nothing to write.
#[no_mangle]
pub extern "system" fn Java_com_spizganed_quickbuds_protocol_TestEngine_nativeNew(mut env: JNIEnv, _this: JObject, json: JString) -> jlong {
    let Some(v) = text(&mut env, &json).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return 0 };
    catch_unwind(|| Engine::from_json(&v)).ok().flatten().map_or(0, |e| Box::into_raw(Box::new(Mutex::new(e))) as jlong)
}

/// A look at the buds as JSON; what to do next comes back as JSON.
#[no_mangle]
pub extern "system" fn Java_com_spizganed_quickbuds_protocol_TestEngine_nativeLook(mut env: JNIEnv, _this: JObject, h: jlong, json: JString) -> jstring {
    let Some(v) = text(&mut env, &json).and_then(|t| serde_json::from_str::<Value>(&t).ok()).filter(|_| h != 0) else { return std::ptr::null_mut() };
    // SAFETY: `h` comes from `nativeNew`. `TestEngine` calls it on the main thread only, and not after `nativeFree`.
    let m = unsafe { &*(h as *const Mutex<Engine>) };
    let r = catch_unwind(AssertUnwindSafe(|| m.lock().unwrap_or_else(|e| e.into_inner()).look_json(&v).to_string())).ok();
    out(&mut env, r)
}

#[no_mangle]
pub extern "system" fn Java_com_spizganed_quickbuds_protocol_TestEngine_nativeFree(_env: JNIEnv, _this: JObject, h: jlong) {
    if h == 0 { return; }
    // SAFETY: `h` comes from `nativeNew` and is freed once: `TestEngine.close` clears its copy.
    let _ = catch_unwind(|| drop(unsafe { Box::from_raw(h as *mut Mutex<Engine>) }));
}
