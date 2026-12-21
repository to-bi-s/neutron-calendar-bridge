//! Proton Calendar for Neutron Calendar Bridge: sign-in, keys, calendars, events and change feeds, as the app's
//! TypeScript library (client/) does them. Every file names the Proton code it follows ("Upstream").

pub mod busy;
pub mod client;
pub mod colours;
pub mod control;
pub mod crypto;
pub mod duration;
pub mod email;
pub mod error;
pub mod events;
pub mod feed;
pub mod html;
pub mod ical;
pub mod language;
pub mod people;
pub mod recurrence;
pub mod reminders;
pub mod time;
pub mod transport;
pub mod video;
pub mod writing;
pub mod zones;

pub use client::{Client, Credentials, Identity, Nobody, Owner, SecondFactorRequest, Session};
pub use error::{Error, Result};
