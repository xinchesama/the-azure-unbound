//! MEIOU & Taxes v3.0 autonomous economy kernel (`mt_econ`).
//!
//! All heavy state lives in dense preallocated SoA buffers and hot-path
//! simulation routines perform zero heap allocations.

pub mod fiscal;
pub mod geography;
pub mod goods;
pub mod industry;
pub mod market;
pub mod persist;
pub mod population;
pub mod property;
pub mod trade;
pub mod ui_project;
pub mod world;
