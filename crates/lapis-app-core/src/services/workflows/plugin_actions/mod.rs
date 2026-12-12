//! Plugin actions that run server-native operations (SRV-WFL-032 to SRV-WFL-036).
mod catalog;
mod declared;
mod hub;

pub(super) use declared::{from_wire, to_wire};
pub(super) use hub::ActionHub;
