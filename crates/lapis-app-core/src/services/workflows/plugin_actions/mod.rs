//! Plugin actions that run server-native operations (SRV-WFL-034 to SRV-WFL-038).
mod catalog;
mod declared;
mod executor;
mod hub;

pub(super) use declared::{from_wire, to_wire};
pub(super) use executor::PluginActionExecutor;
pub(super) use hub::ActionHub;
