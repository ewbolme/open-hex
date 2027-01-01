//! Helpers shared by the tests of `ai_gym`: a small border war as plain data, seats that follow a
//! script, hand-made records, scratch directories, seat programs and runs of the real tool.

// Each test binary compiles this module and uses only a part of it.
#![allow(dead_code)]

pub mod catalog;
pub mod games;
pub mod git;
pub mod milestones;
pub mod orders;
pub mod pack;
pub mod records;
pub mod scenario;
pub mod scratch;
pub mod scratch_repository;
pub mod scripted_seat;
#[cfg(unix)]
pub mod seat_programs;
pub mod tool;
pub mod tournaments;
