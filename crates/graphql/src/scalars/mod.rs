pub mod uint32;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

pub use uint32::Uint32;

/// Wire-side scalar wrapper around [`warp_core::ServerTimestamp`].
///
/// The cynic `Scalar` impl can only be written in the crate that owns the type, so the
/// GraphQL layer keeps this local wrapper while app-side storage uses the core type
/// directly. Conversions go both ways; `Deref` keeps read-side call sites unchanged.
#[derive(Copy, Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Ord, PartialOrd)]
#[repr(transparent)]
pub struct Time(warp_core::ServerTimestamp);

impl Time {
    pub fn new(time: warp_core::ServerTimestamp) -> Self {
        Self(time)
    }

    pub fn inner(self) -> warp_core::ServerTimestamp {
        self.0
    }
}

impl std::ops::Deref for Time {
    type Target = warp_core::ServerTimestamp;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl From<warp_core::ServerTimestamp> for Time {
    fn from(value: warp_core::ServerTimestamp) -> Self {
        Self(value)
    }
}

impl From<DateTime<Utc>> for Time {
    fn from(value: DateTime<Utc>) -> Self {
        Self(warp_core::ServerTimestamp::from(value))
    }
}

impl From<Time> for warp_core::ServerTimestamp {
    fn from(value: Time) -> Self {
        value.0
    }
}
