//! Music-reactive lighting: PipeWire capture → FFT → per-key frames over the N-KEY hidraw node.
pub mod perkey;
pub mod geometry;
pub mod analyze;
pub mod render;
pub mod director;
pub mod show;
#[cfg(test)]
mod demo;
pub mod worker;
