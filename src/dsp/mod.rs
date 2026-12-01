//! The lo-fi signal processing, free of any plugin API so it can be tested on its own.

pub mod degrade;
pub mod delay;
pub mod engine;
pub mod filters;
pub mod noise;
pub mod oversampling;
pub mod quantize;
pub mod saturate;
pub mod space;
pub mod tone;
pub mod wobble;
