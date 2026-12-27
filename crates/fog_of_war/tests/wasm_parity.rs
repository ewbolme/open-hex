//! Native and `wasm32-unknown-unknown` determinism and panic-free parity tests verifying exact
//! architecture-independent visible `HexId` sets (including hexes `>= 32`), pinned canonical
//! SHA-256 byte-stream digests, capitulation/spawn visibility updates, `state_revision` /
//! `chunk_revision` stamps, and `FowView` / `RenderSlice` structural parity (`INV-1 / G-1`,
//! `INV-5 / G-5`).

mod common;

use common::{
    AllowAllValidator, baseline_world, hex_id, major_nation, minor_nation, sha256_hex, slug,
};
use fog_of_war::{
    FowError, FowErrorCode, FowSession, FowView, HexVisibility, apply_recon_sweep,
    apply_recon_sweep_radius, clear_side_transient_reveals, derive_side_visibility,
};
use sim_core::{EconomyAction, HexId, HexRect, SafeI64, SideId, TurnAction};

/// Exact Turn-0 persistent visible `HexId` set for Allies on `baseline_world` (includes `>= 32`).
const EXPECTED_ALLIES_INITIAL_HEXES: &[u32] = &[
    0, 1, 2, 3, 8, 9, 10, 11, 16, 17, 18, 19, 24, 25, 26, 27, 32, 33, 34,
];

/// Exact Turn-0 persistent visible `HexId` set for Axis on `baseline_world`.
const EXPECTED_AXIS_INITIAL_HEXES: &[u32] = &[
    1, 2, 3, 4, 5, 6, 7, 9, 10, 11, 12, 13, 14, 15, 18, 19, 20, 21, 22, 23, 28, 29, 30, 31,
];

/// Exact Turn-0 persistent visible `HexId` set for `neutral_norway` (includes `32`, `33`).
const EXPECTED_NORWAY_INITIAL_HEXES: &[u32] = &[24, 25, 32, 33];

/// Exact Allies visible `HexId` set after sweeping `(7, 0)` and radius-1 corner `(7, 4)`.
const EXPECTED_ALLIES_POST_SWEEP_HEXES: &[u32] = &[
    0, 1, 2, 3, 7, 8, 9, 10, 11, 16, 17, 18, 19, 24, 25, 26, 27, 31, 32, 33, 34, 38, 39,
];

/// Exact Allies visible `HexId` set after USA capitulates (losing `(3, 0) = 3`).
const EXPECTED_ALLIES_POST_USA_CAPITULATION_HEXES: &[u32] = &[
    0, 1, 2, 8, 9, 10, 11, 16, 17, 18, 19, 24, 25, 26, 27, 32, 33, 34,
];

/// Exact Allies visible `HexId` set after Poland spawns under UK and owns `(7, 4) = 39`.
const EXPECTED_ALLIES_POST_POLAND_SPAWN_HEXES: &[u32] = &[
    0, 1, 2, 8, 9, 10, 11, 16, 17, 18, 19, 24, 25, 26, 27, 32, 33, 34, 39,
];

/// Pinned SHA-256 digest of `EXPECTED_ALLIES_INITIAL_HEXES` encoded as `u32::to_be_bytes()`.
const PINNED_ALLIES_INITIAL_STREAM_SHA256: &str =
    "9f14ec2ddd43eef230feb9acade90b071f2a0dd86d3c5c344eb5ab7b658e720c";

/// Pinned SHA-256 digest of `EXPECTED_ALLIES_POST_SWEEP_HEXES` encoded as `u32::to_be_bytes()`.
const PINNED_ALLIES_POST_SWEEP_STREAM_SHA256: &str =
    "2eec5d0e67e4f7c360027dd02fa85a8e81e71a3e043ec0db57187ddac8a0b5e2";

/// Encodes `hexes` as canonical big-endian `u32` bytes and returns the lowercase SHA-256 hex digest.
fn canonical_hex_stream_digest(hexes: &[HexId]) -> String {
    let mut byte_stream = Vec::with_capacity(hexes.len() * 4);
    for hex in hexes {
        byte_stream.extend_from_slice(&hex.0.to_be_bytes());
    }
    sha256_hex(&byte_stream)
}

/// Converts raw `u32` hex indices into a `Vec<HexId>`.
fn hex_ids(raw_indices: &[u32]) -> Vec<HexId> {
    raw_indices.iter().copied().map(HexId).collect()
}

/// Verifies exact architecture-independent persistent visibility masks (including hexes `>= 32`),
/// pinned SHA-256 byte-stream digests, corner recon clamping (`added_corner == 3`), reveal
/// clearing, USA capitulation stripping, and Poland spawn expansion across native and `wasm32`
/// (`INV-1 / G-1`).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn wasm_visibility_and_transient_lifecycle_match_pinned_cross_architecture_expectations() {
    let mut world = baseline_world(701);
    let allies: SideId = slug("allies");
    let axis: SideId = slug("axis");
    let neutral_norway: SideId = slug("neutral_norway");

    let initial_allies = derive_side_visibility(&world, &allies).expect("derive allies");
    let initial_axis = derive_side_visibility(&world, &axis).expect("derive axis");
    let initial_norway = derive_side_visibility(&world, &neutral_norway).expect("derive norway");

    let allies_hexes: Vec<HexId> = initial_allies.iter_visible_hexes().collect();
    let axis_hexes: Vec<HexId> = initial_axis.iter_visible_hexes().collect();
    let norway_hexes: Vec<HexId> = initial_norway.iter_visible_hexes().collect();

    assert_eq!(allies_hexes, hex_ids(EXPECTED_ALLIES_INITIAL_HEXES));
    assert_eq!(initial_allies.visible_hex_count(), 19);
    assert_eq!(
        canonical_hex_stream_digest(&allies_hexes),
        PINNED_ALLIES_INITIAL_STREAM_SHA256
    );
    assert_eq!(axis_hexes, hex_ids(EXPECTED_AXIS_INITIAL_HEXES));
    assert_eq!(initial_axis.visible_hex_count(), 24);
    assert_eq!(norway_hexes, hex_ids(EXPECTED_NORWAY_INITIAL_HEXES));
    assert_eq!(initial_norway.visible_hex_count(), 4);

    assert_eq!(
        apply_recon_sweep(&mut world, &allies, &[hex_id(7, 0)]).expect("sweep (7, 0)"),
        1
    );
    let added_corner =
        apply_recon_sweep_radius(&mut world, &allies, hex_id(7, 4), 1).expect("corner sweep");
    assert_eq!(added_corner, 3);

    let post_sweep = derive_side_visibility(&world, &allies).expect("derive post-sweep allies");
    let post_sweep_hexes: Vec<HexId> = post_sweep.iter_visible_hexes().collect();
    assert_eq!(
        post_sweep.visibility_of(hex_id(7, 0)),
        HexVisibility::Transient
    );
    assert_eq!(
        post_sweep.visibility_of(hex_id(7, 4)),
        HexVisibility::Transient
    );
    assert_eq!(post_sweep_hexes, hex_ids(EXPECTED_ALLIES_POST_SWEEP_HEXES));
    assert_eq!(post_sweep.visible_hex_count(), 23);
    assert_eq!(
        canonical_hex_stream_digest(&post_sweep_hexes),
        PINNED_ALLIES_POST_SWEEP_STREAM_SHA256
    );

    clear_side_transient_reveals(&mut world, &allies).expect("clear allies reveals");
    let cleared = derive_side_visibility(&world, &allies).expect("derive cleared allies");
    let cleared_hexes: Vec<HexId> = cleared.iter_visible_hexes().collect();
    assert_eq!(cleared.visibility_of(hex_id(7, 0)), HexVisibility::Unseen);
    assert_eq!(cleared_hexes, hex_ids(EXPECTED_ALLIES_INITIAL_HEXES));

    // Capitulating USA removes exact hex (3, 0) = 3; spawning Poland with (7, 4) = 39 adds hex 39.
    world
        .capitulate_nation(&major_nation("usa"))
        .expect("capitulate USA");
    let post_capitulation_hexes: Vec<HexId> = derive_side_visibility(&world, &allies)
        .expect("derive post-capitulation")
        .iter_visible_hexes()
        .collect();
    assert_eq!(
        post_capitulation_hexes,
        hex_ids(EXPECTED_ALLIES_POST_USA_CAPITULATION_HEXES)
    );

    world
        .align_or_spawn_minor_nation(&slug("poland"), &slug("uk"), Some(slug("uk_theater_west")))
        .expect("spawn Poland under UK");
    world
        .set_hex_owner(hex_id(7, 4), Some(minor_nation("poland")))
        .expect("assign Poland capital (7, 4)");
    let post_spawn_hexes: Vec<HexId> = derive_side_visibility(&world, &allies)
        .expect("derive post-spawn")
        .iter_visible_hexes()
        .collect();
    assert_eq!(
        post_spawn_hexes,
        hex_ids(EXPECTED_ALLIES_POST_POLAND_SPAWN_HEXES)
    );
}

/// Verifies `FowView` & `RenderSlice` exact counts, JSON round-trip, `state_revision == 2`,
/// preserved `chunk_revision == 1` after an economy-only Stage 2 action, and bit-identical
/// repeated-run SHA-256 digests on native and `wasm32` (`INV-1`, `INV-5`).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn wasm_fow_view_render_slice_digests_and_revisions_are_deterministic() {
    let run_sequence = || {
        let mut session = FowSession::new(baseline_world(702));
        let allies: SideId = slug("allies");
        let viewport = HexRect {
            min_x: 0,
            min_y: 0,
            max_x: 7,
            max_y: 4,
        };

        let initial_fow = session.fow_view(&allies).expect("initial FowView");
        let initial_render = session
            .render_slice(&allies, viewport)
            .expect("initial RenderSlice");
        assert_eq!(initial_fow.state_revision, 1);
        assert_eq!(initial_render.state_revision(), 1);
        assert_eq!(initial_render.chunks()[0].chunk_revision, 1);

        session.begin_stage2().expect("enter Stage 2");
        let action = TurnAction::Economy {
            action: EconomyAction::InvestResearch {
                tech_track_id: slug("armor"),
                ic_spend: SafeI64::new(5).expect("safe"),
            },
        };
        session
            .execute_action(&AllowAllValidator, &action, |world| {
                world
                    .set_tech_progress_ic(&slug("uk"), &slug("armor"), 5)
                    .map_err(|_| FowError {
                        code: FowErrorCode::SimCoreError,
                        message: "tech progress failed",
                    })?;
                Ok((Vec::new(), Vec::new()))
            })
            .expect("Stage 2 action");
        let post_stage2 = session.finish_stage2().expect("finish Stage 2");
        let post_render = session
            .render_slice(&allies, viewport)
            .expect("post-Stage 2 RenderSlice");

        // Exact revision and structural assertions.
        assert_eq!(post_stage2.state_revision, 2);
        assert_eq!(post_render.state_revision(), 2);
        assert_eq!(
            post_render.chunks()[0].chunk_revision,
            1,
            "economy-only Stage 2 action must preserve chunk_revision == 1"
        );
        assert_eq!(post_stage2.map_width, 8);
        assert_eq!(post_stage2.map_height, 5);
        assert_eq!(post_stage2.hexes.len(), 34);
        assert_eq!(post_stage2.friendly_ground_units.len(), 3);
        assert_eq!(post_stage2.friendly_port_ships.len(), 3);
        assert_eq!(post_stage2.friendly_air_wings.len(), 1);
        assert_eq!(post_stage2.spotted_task_forces.len(), 1);
        assert_eq!(post_stage2.economy.tech_progress_ic["uk"]["armor"].get(), 5);

        assert_eq!(post_render.chunks().len(), 1);
        assert_eq!(post_render.chunks()[0].hexes.len(), 40);
        assert_eq!(post_render.chunks()[0].detailed_ground_units.len(), 3);
        assert_eq!(post_render.chunks()[0].detailed_port_ships.len(), 3);
        assert_eq!(post_render.chunks()[0].detailed_air_wings.len(), 1);
        assert_eq!(post_render.chunks()[0].spotted_task_forces.len(), 1);
        assert_eq!(post_render.command_links().len(), 1);
        assert_eq!(post_render.convoy_routes().len(), 1);

        let fow_json = serde_json::to_string(&post_stage2).expect("serialize FowView");
        assert_eq!(
            FowView::from_json_str(&fow_json).expect("round-trip FowView on wasm32"),
            post_stage2
        );
        let render_json = serde_json::to_string(&post_render).expect("serialize RenderSlice");

        (
            sha256_hex(fow_json.as_bytes()),
            sha256_hex(render_json.as_bytes()),
        )
    };

    let first_run = run_sequence();
    let second_run = run_sequence();
    assert_eq!(first_run, second_run);
    assert_eq!(first_run.0.len(), 64);
    assert_eq!(first_run.1.len(), 64);
}

/// Verifies invalid sides, out-of-bounds hexes, observer violations, stage violations, and malformed
/// wire JSON fail closed without panicking on `wasm32` (`INV-5`).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn wasm_invalid_inputs_fail_closed_without_panicking() {
    let mut session = FowSession::new(baseline_world(703));

    assert_eq!(
        session
            .fow_view(&slug("unknown_side"))
            .expect_err("unknown side")
            .code,
        FowErrorCode::UnknownSide
    );
    assert_eq!(
        session
            .fow_view(&slug("neutral_poland"))
            .expect_err("inactive neutral")
            .code,
        FowErrorCode::InactiveSide
    );
    assert_eq!(
        session
            .apply_recon_sweep(&slug("allies"), &[HexId(9_999)])
            .expect_err("OOB sweep")
            .code,
        FowErrorCode::OutOfBounds
    );
    assert_eq!(
        session
            .observer_view()
            .expect_err("pre-victory observer")
            .code,
        FowErrorCode::ObserverNotAllowed
    );
    assert_eq!(
        session
            .stage2_validation_view()
            .expect_err("stage2 view outside Stage 2")
            .code,
        FowErrorCode::StageViolation
    );
    assert_eq!(
        FowView::from_json_str(r#"{"map_width":0}"#)
            .expect_err("invalid FowView JSON")
            .code,
        FowErrorCode::SerializationError
    );
}
