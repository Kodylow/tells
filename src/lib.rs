#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]

mod habits;
mod text;
mod verify;

pub use habits::{Finding, check};
pub use verify::{Change, ChangeKind, verify};
