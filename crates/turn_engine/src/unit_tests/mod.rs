//! Crate-internal unit tests for pure `turn_engine` guards, `AttackHex` pre-check and error-path
//! support teardown, facility reconciliation edge cases, and write-fence poisoning without
//! expanding the public API (`G-2`, `G-3`, `G-7`, `INV-3`, `INV-4`, `INV-6`, `INV-7`).

mod attack_and_reconciliation;
mod epoch_headroom;
mod write_fence;
