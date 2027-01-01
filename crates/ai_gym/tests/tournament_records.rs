//! The record files of a tournament and the values from the milestone file that its games are
//! played with (design §2.2.4; G-6, INV-9).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::fs;
use std::num::NonZeroUsize;

use ai_gym::{GymErrorCode, run_tournament};
use common::scratch::ScratchDirectory;
use common::tournaments::{plan_with_records, run, with_border_milestones, written_record};

/// Every game leaves its record under the names of its entries and its seed.
#[test]
fn records_are_named_after_entries_and_seed() {
    let directory = ScratchDirectory::new();
    let mut plan = plan_with_records(&directory);
    plan.seeds = vec![1939, 1940];
    let table = run(&plan, 2);
    let mut names: Vec<_> = fs::read_dir(directory.path().join("records"))
        .expect("the record directory was made")
        .map(|entry| entry.expect("a readable directory").file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["anvil+anvil+1939.json", "anvil+anvil+1940.json"]);
    assert_eq!(written_record(&directory).outcome, table.games[0].outcome);
    assert!(table.unwritten_records.is_empty());
}

/// A record replaces the one of an earlier run.
#[test]
fn record_replaces_an_older_file() {
    let directory = ScratchDirectory::new();
    directory.write("records/anvil+anvil+1939.json", "an older record");
    run(&plan_with_records(&directory), 1);
    assert_eq!(written_record(&directory).seed, 1939);
}

/// A record that cannot be written is listed, and the run goes on.
#[test]
fn unwritten_record_is_listed() {
    let directory = ScratchDirectory::new();
    // A directory that holds something stands where the record belongs.
    directory.write("records/anvil+anvil+1939.json/occupied", "");
    let mut plan = plan_with_records(&directory);
    plan.seeds = vec![1939, 1940];
    let table = run(&plan, 2);
    assert_eq!(table.games.len(), 2);
    let [unwritten] = table.unwritten_records.as_slice() else {
        panic!("one record is unwritten: {:?}", table.unwritten_records);
    };
    assert!(unwritten.contains("anvil+anvil+1939"), "{unwritten}");
}

/// A record directory that cannot be made stops the run before any game.
#[test]
fn record_directory_that_cannot_be_made_is_an_error() {
    let directory = ScratchDirectory::new();
    let file = directory.write("file", "");
    let mut plan = plan_with_records(&directory);
    plan.record_dir = Some(file.join("records"));
    let error = run_tournament(&plan, NonZeroUsize::MIN).expect_err("no directory");
    assert_eq!(error.code, GymErrorCode::RecordWrite);
}

/// The games use the reach and the wing value of the milestone file.
#[test]
fn games_use_the_values_of_the_milestone_file() {
    let directory = ScratchDirectory::new();
    let mut plan = plan_with_records(&directory);
    with_border_milestones(&mut plan, &directory);
    let thresholds = plan.expectations.as_mut();
    let thresholds = thresholds.and_then(|expectations| expectations.competence.as_mut());
    let thresholds = thresholds.expect("fixture: the file has thresholds");
    thresholds.land_contact_reach = 3;
    thresholds.support_wing_min_ground_attack = 5;
    run(&plan, 1);
    let record = written_record(&directory);
    assert_eq!(record.land_contact_reach, 3);
    assert_eq!(record.support_wing_min_ground_attack, 5);
}
