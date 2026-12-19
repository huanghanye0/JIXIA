#![forbid(unsafe_code)]

//! Pure domain rules for spaces, policies and configurations.
//!
//! The crate has no runtime IO dependencies. SQLx implementations live in
//! `crates/kernel` and depend on the rules defined here.

pub mod configuration;
pub mod error;
pub mod policy;
pub mod space;

pub use configuration::next_configuration_version;
pub use error::SpaceError;
pub use policy::{validate_capability_id, validate_policy_target};
pub use space::{
    can_read_space_pure, parse_policy_effect, parse_space_status, parse_visibility,
    policy_effect_as_str, space_status_as_str, visibility_as_str,
};
