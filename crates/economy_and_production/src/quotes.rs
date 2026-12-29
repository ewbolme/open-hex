//! Pure cost projection helpers, infrastructure efficiency scaling, and safe-JS saturation
//! utilities shared across economy phases, action validation, and execution (`G-1`, `INV-4`,
//! `INV-5`).

use sim_core::{BPS_SCALE, MAX_JS_SAFE_INT, MaterialId, MaterialMap, material_amount};

use crate::error::{EconomyError, EconomyErrorCode};
use crate::types::{InfraRepairQuoteInput, ReinforceBaseCosts, ReinforceCostQuote};
use crate::{INFRA_REPAIR_STEP_POINTS, MAX_INFRA_DAMAGE, REINFORCE_STEP_BPS};

/// Computes land-hex industrial and extraction efficiency in basis points (`0..=10_000`) from
/// `infra_damage` (`0` damage = `10_000` bps; `>= MAX_INFRA_DAMAGE` = `0` bps).
pub(crate) fn hex_efficiency_bps(infra_damage: u16) -> u16 {
    let clamped_damage = infra_damage.min(MAX_INFRA_DAMAGE);
    (MAX_INFRA_DAMAGE - clamped_damage) * 100
}

/// Clamps an `i128` value deterministically into the non-negative safe-JS range
/// `0..=MAX_JS_SAFE_INT`.
pub(crate) fn clamp_i128_to_safe_i64(amount: i128) -> i64 {
    let clamped = amount.clamp(0, i128::from(MAX_JS_SAFE_INT));
    i64::try_from(clamped).unwrap_or(MAX_JS_SAFE_INT)
}

/// Adds `delta` onto `current` using widened `i128` arithmetic, saturating into
/// `0..=MAX_JS_SAFE_INT`.
pub(crate) fn saturating_add_safe_i64(current: i64, delta: i64) -> i64 {
    clamp_i128_to_safe_i64(i128::from(current).saturating_add(i128::from(delta)))
}

/// Adds a non-negative `delta` to `material_id` in `materials`, saturating at `MAX_JS_SAFE_INT`
/// and keeping zero entries absent.
pub(crate) fn saturating_add_material_amount(
    materials: &mut MaterialMap,
    material_id: &MaterialId,
    delta: i64,
) {
    if delta <= 0 {
        return;
    }
    let updated = saturating_add_safe_i64(material_amount(materials, material_id), delta);
    if updated > 0 {
        materials.insert(material_id.clone(), updated);
    }
}

/// Scales a non-negative base cost by `added_bps / 10_000` with ceiling rounding, enforcing
/// `<= MAX_JS_SAFE_INT` so positive base costs never round down to zero.
fn scale_reinforce_cost_component(base_cost: i64, added_bps: u16) -> Result<i64, EconomyError> {
    if base_cost == 0 {
        return Ok(0);
    }
    let product = i128::from(base_cost)
        .checked_mul(i128::from(added_bps))
        .ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::IntegerOverflow,
                "reinforcement cost scaling product overflowed i128",
            )
        })?;
    let rounded_numerator = product
        .checked_add(i128::from(BPS_SCALE - 1))
        .ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::IntegerOverflow,
                "reinforcement cost ceiling rounding overflowed i128",
            )
        })?;
    let scaled = rounded_numerator / i128::from(BPS_SCALE);
    if scaled > i128::from(MAX_JS_SAFE_INT) {
        return Err(EconomyError::new(
            EconomyErrorCode::IntegerOverflow,
            "scaled reinforcement cost exceeds MAX_JS_SAFE_INT",
        ));
    }
    i64::try_from(scaled).map_err(|_| {
        EconomyError::new(
            EconomyErrorCode::IntegerOverflow,
            "scaled reinforcement cost exceeded i64 bounds",
        )
    })
}

/// Computes proportional ceiling reinforcement or port repair costs for a single bounded step.
///
/// Restores up to [`REINFORCE_STEP_BPS`] basis points without exceeding `sim_core::BPS_SCALE`
/// and rounds every positive cost component up via checked `i128` arithmetic while stripping
/// explicit zero entries from `material_costs`.
///
/// # Errors
///
/// Returns [`EconomyErrorCode::PreconditionFailed`] on negative base costs or invalid
/// `current_bps` (`0` or `>= 10_000`), or [`EconomyErrorCode::IntegerOverflow`] if any scaled
/// output exceeds `sim_core::MAX_JS_SAFE_INT`.
pub fn compute_reinforce_cost(
    base: ReinforceBaseCosts<'_>,
    current_bps: u16,
) -> Result<ReinforceCostQuote, EconomyError> {
    if current_bps == 0 || current_bps >= BPS_SCALE {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "current strength basis points must be strictly between 0 and BPS_SCALE",
        ));
    }
    if base.ic_cost < 0
        || base.manpower_cost < 0
        || base.material_costs.values().any(|&quantity| quantity < 0)
    {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "reinforcement base costs must be non-negative",
        ));
    }

    let added_bps = (BPS_SCALE - current_bps).min(REINFORCE_STEP_BPS);
    let ic_cost = scale_reinforce_cost_component(base.ic_cost, added_bps)?;
    let manpower_cost = scale_reinforce_cost_component(base.manpower_cost, added_bps)?;

    let mut scaled_materials = MaterialMap::new();
    for (material_id, &base_quantity) in base.material_costs {
        if base_quantity > 0 {
            let scaled_quantity = scale_reinforce_cost_component(base_quantity, added_bps)?;
            if scaled_quantity > 0 {
                scaled_materials.insert(material_id.clone(), scaled_quantity);
            }
        }
    }

    Ok(ReinforceCostQuote {
        added_bps,
        ic_cost,
        manpower_cost,
        material_costs: scaled_materials,
    })
}

/// Computes bounded infrastructure damage points repaired for `input`, clamped to
/// [`MAX_INFRA_DAMAGE`].
///
/// Non-positive `ic_spend` returns `Ok(0)`. Positive spends compute the integer quotient
/// `(ic_spend * INFRA_REPAIR_STEP_POINTS) / cost_per_step` in checked `i128` arithmetic and
/// clamp the result at [`MAX_INFRA_DAMAGE`].
///
/// # Errors
///
/// Returns [`EconomyErrorCode::PreconditionFailed`] when `input.cost_per_step <= 0`.
pub fn compute_infra_repair_points(input: InfraRepairQuoteInput) -> Result<u16, EconomyError> {
    if input.cost_per_step <= 0 {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "infrastructure repair cost per step must be positive",
        ));
    }
    if input.ic_spend <= 0 {
        return Ok(0);
    }

    let scaled_points = i128::from(input.ic_spend)
        .checked_mul(i128::from(INFRA_REPAIR_STEP_POINTS))
        .ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::IntegerOverflow,
                "infrastructure repair numerator overflowed i128",
            )
        })?;
    let repaired_points = scaled_points / i128::from(input.cost_per_step);
    let clamped_points = repaired_points.min(i128::from(MAX_INFRA_DAMAGE));
    u16::try_from(clamped_points).map_err(|_| {
        EconomyError::new(
            EconomyErrorCode::IntegerOverflow,
            "clamped infrastructure repair points exceeded u16 bounds",
        )
    })
}

/// Builds a canonical zero-stripped copy of `source` for outcome reporting.
pub(crate) fn strip_zero_materials(source: &MaterialMap) -> MaterialMap {
    source
        .iter()
        .filter(|(_, quantity)| **quantity > 0)
        .map(|(material_id, &quantity)| (material_id.clone(), quantity))
        .collect()
}
