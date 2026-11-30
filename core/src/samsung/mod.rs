//! Samsung Galaxy Buds. The framing, the message ids and the layouts come from two open-source clients, used as a
//! source of facts only; no code is copied:
//! - GalaxyBudsClient (<https://github.com/timschneeb/GalaxyBudsClient>), GPL-3.0.
//! - Gadgetbridge (<https://codeberg.org/Freeyourgadget/Gadgetbridge>), AGPL-3.0.
//!
//! docs/SAMSUNG-PROTOCOL.md has every fact with its source.
pub mod app_json;
pub mod driver;
pub mod models;
pub mod msg;
pub mod packet;
