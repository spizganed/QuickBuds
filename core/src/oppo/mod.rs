//! The OPPO, OnePlus and realme protocol: the model data (`models.json`), the shared ids and types, the decode
//! bridge to typed events, and the row rules. The frames, commands and messages are in `wire`, `cmd` and `msg`.
pub mod app_json;
pub mod driver;
pub mod eq_logic;
pub mod profile;
pub mod protocol;
pub mod row_rules;
pub mod types;
