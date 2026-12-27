//! Domain-separated stateless SHA-256 counter PRNG streams (`CINV-1`, `RSK-097`, `RSK-122`).

use scenario_schema::{
    AirWingId, ConvoyRouteId, EventId, HexId, MajorPowerId, RoleId, SeaZoneId, ShipId, SideId,
    TaskForceId, TechTrackId, UnitId, WeatherZoneId,
};
use sha2::{Digest, Sha256};

use crate::BPS_SCALE;
use crate::error::{SimError, SimErrorCode};
use crate::hash::{write_hex_id, write_str};

/// Domain separator for authoritative simulation PRNG draws (`design.md` §2.4.3).
const SIM_RNG_DOMAIN: &[u8] = b"open-hex:sim-rng:v1\0";
/// Domain separator for Fog-of-War-isolated AI PRNG draws (`design.md` §2.4.3).
const AI_RNG_DOMAIN: &[u8] = b"open-hex:ai-rng:v1\0";

/// Numeric phase discriminator for simulation PRNG streams.
///
/// Reserved ranges: `0..100` `sim_core`/`fog_of_war`, `100..200` `ground_and_supply`,
/// `200..300` `economy_and_production`, `300..400` `campaign_and_events`,
/// `400..500` `naval_and_air_ops`, `500..600` `turn_engine`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct SimPhaseId(pub u16);

/// Domain discriminator separating simulation subsystems in [`SimRngKey`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum SimDomainId {
    /// Ground movement, combat, and supply domain.
    Ground = 0,
    /// Economy, industrial capacity, research, and production domain.
    Economy = 1,
    /// Diplomacy, weather, and declarative campaign events domain.
    Campaign = 2,
    /// Naval, convoy, and air operations domain.
    NavalAir = 3,
    /// Turn orchestration and transition engine domain.
    TurnEngine = 4,
}

/// Typed, collision-free entity key distinguishing concurrent simulation RNG streams.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntityRngKey {
    /// Single ground unit stream.
    Unit(UnitId),
    /// Ground combat engagement pair stream.
    GroundCombat {
        /// Attacking ground unit identifier.
        attacker: UnitId,
        /// Defending ground unit identifier.
        defender: UnitId,
    },
    /// Per-power hardware technology research roll stream.
    TechResearch {
        /// Researching major power identifier.
        major_power: MajorPowerId,
        /// Target technology track identifier.
        tech_track: TechTrackId,
    },
    /// Seasonal weather zone roll stream.
    WeatherZone(WeatherZoneId),
    /// Sea zone search or weather stream.
    SeaZone(SeaZoneId),
    /// Single naval task force stream.
    TaskForce(TaskForceId),
    /// Single air wing stream.
    AirWing(AirWingId),
    /// Single ship stream.
    Ship(ShipId),
    /// Naval engagement pair stream.
    NavalEngagement {
        /// Attacking task force identifier.
        attacker: TaskForceId,
        /// Defending task force identifier.
        defender: TaskForceId,
    },
    /// Air engagement pair stream.
    AirEngagement {
        /// Attacking air wing identifier.
        attacker: AirWingId,
        /// Defending air wing identifier.
        defender: AirWingId,
    },
    /// Sea convoy route stream.
    ConvoyRoute(ConvoyRouteId),
    /// Air sector operation stream keyed by target hex and acting side.
    AirSector {
        /// Target sector hex identifier.
        hex: HexId,
        /// Acting faction side identifier.
        side: SideId,
    },
    /// Declarative campaign event stream.
    Event(EventId),
}

/// Authoritative simulation PRNG stream key (`open-hex:sim-rng:v1`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SimRngKey {
    /// Campaign match seed.
    pub match_seed: u64,
    /// 1-based campaign turn number.
    pub turn: u32,
    /// Subsystem phase identifier.
    pub phase_id: SimPhaseId,
    /// Subsystem domain identifier.
    pub domain_id: SimDomainId,
    /// Entity-scoped stream discriminator.
    pub entity_key: EntityRngKey,
    /// Authoritative world action sequence number.
    pub action_seq: u64,
}

/// Extracts the first 8 big-endian bytes of a 32-byte digest into a `u64`.
const fn first_u64_be(digest: [u8; 32]) -> u64 {
    let [b0, b1, b2, b3, b4, b5, b6, b7, ..] = digest;
    u64::from_be_bytes([b0, b1, b2, b3, b4, b5, b6, b7])
}

/// Performs unbiased strict-inequality rejection sampling over a stateless counter draw function,
/// updating `draw_idx` atomically upon acceptance and failing closed on zero bound or `u32::MAX`.
fn sample_bounded_u64(
    bound: u64,
    draw_idx: &mut u32,
    mut draw_u64_at: impl FnMut(u32) -> u64,
) -> Result<u64, SimError> {
    if bound == 0 {
        return Err(SimError::new(
            SimErrorCode::InvalidStateTransition,
            "PRNG upper bound must be greater than zero",
        ));
    }

    let threshold = u64::MAX - (u64::MAX % bound);
    let mut cursor = *draw_idx;
    loop {
        let next_cursor = cursor.checked_add(1).ok_or_else(|| {
            SimError::new(
                SimErrorCode::IntegerOverflow,
                "PRNG draw index reached u32::MAX",
            )
        })?;
        let sample = draw_u64_at(cursor);
        cursor = next_cursor;
        if sample < threshold {
            *draw_idx = cursor;
            return Ok(sample % bound);
        }
    }
}

/// Draws a basis-point sample in `0..BPS_SCALE` using [`sample_bounded_u64`].
fn sample_bps(draw_idx: &mut u32, draw_u64_at: impl FnMut(u32) -> u64) -> Result<u16, SimError> {
    let bounded = sample_bounded_u64(u64::from(BPS_SCALE), draw_idx, draw_u64_at)?;
    u16::try_from(bounded).map_err(|_| {
        SimError::new(
            SimErrorCode::IntegerOverflow,
            "basis-point sample exceeded u16 range",
        )
    })
}

/// Streams an [`EntityRngKey`] with its pinned `u8` discriminant into `hasher`.
fn write_entity_rng_key(hasher: &mut Sha256, entity_key: &EntityRngKey) {
    match entity_key {
        EntityRngKey::Unit(id) => {
            hasher.update([0u8]);
            write_str(hasher, id.as_str());
        }
        EntityRngKey::GroundCombat { attacker, defender } => {
            hasher.update([1u8]);
            write_str(hasher, attacker.as_str());
            write_str(hasher, defender.as_str());
        }
        EntityRngKey::TechResearch {
            major_power,
            tech_track,
        } => {
            hasher.update([2u8]);
            write_str(hasher, major_power.as_str());
            write_str(hasher, tech_track.as_str());
        }
        EntityRngKey::WeatherZone(id) => {
            hasher.update([3u8]);
            write_str(hasher, id.as_str());
        }
        EntityRngKey::SeaZone(id) => {
            hasher.update([4u8]);
            write_str(hasher, id.as_str());
        }
        EntityRngKey::TaskForce(id) => {
            hasher.update([5u8]);
            write_str(hasher, id.as_str());
        }
        EntityRngKey::AirWing(id) => {
            hasher.update([6u8]);
            write_str(hasher, id.as_str());
        }
        EntityRngKey::Ship(id) => {
            hasher.update([7u8]);
            write_str(hasher, id.as_str());
        }
        EntityRngKey::NavalEngagement { attacker, defender } => {
            hasher.update([8u8]);
            write_str(hasher, attacker.as_str());
            write_str(hasher, defender.as_str());
        }
        EntityRngKey::AirEngagement { attacker, defender } => {
            hasher.update([9u8]);
            write_str(hasher, attacker.as_str());
            write_str(hasher, defender.as_str());
        }
        EntityRngKey::ConvoyRoute(id) => {
            hasher.update([10u8]);
            write_str(hasher, id.as_str());
        }
        EntityRngKey::AirSector { hex, side } => {
            hasher.update([11u8]);
            write_hex_id(hasher, *hex);
            write_str(hasher, side.as_str());
        }
        EntityRngKey::Event(id) => {
            hasher.update([12u8]);
            write_str(hasher, id.as_str());
        }
    }
}

impl SimRngKey {
    /// Computes 32 deterministic pseudorandom bytes for `draw_idx`.
    pub fn draw_bytes(&self, draw_idx: u32) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(SIM_RNG_DOMAIN);
        hasher.update(self.match_seed.to_be_bytes());
        hasher.update(self.turn.to_be_bytes());
        hasher.update(self.phase_id.0.to_be_bytes());
        hasher.update([self.domain_id as u8]);
        write_entity_rng_key(&mut hasher, &self.entity_key);
        hasher.update(self.action_seq.to_be_bytes());
        hasher.update(draw_idx.to_be_bytes());
        hasher.finalize().into()
    }

    /// Computes a deterministic `u64` from the first 8 big-endian bytes of [`Self::draw_bytes`].
    pub fn draw_u64(&self, draw_idx: u32) -> u64 {
        first_u64_be(self.draw_bytes(draw_idx))
    }

    /// Draws an unbiased uniform integer in `0..bound` using strict-inequality rejection sampling,
    /// incrementing `*draw_idx` via `checked_add(1)` on every attempt.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::InvalidStateTransition`] when `bound == 0`, or
    /// [`SimErrorCode::IntegerOverflow`] if `*draw_idx` would overflow `u32::MAX`.
    pub fn draw_bounded_u64(&self, bound: u64, draw_idx: &mut u32) -> Result<u64, SimError> {
        sample_bounded_u64(bound, draw_idx, |index| self.draw_u64(index))
    }

    /// Draws an unbiased uniform basis-point sample in `0..BPS_SCALE`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::IntegerOverflow`] if `*draw_idx` would overflow `u32::MAX`.
    pub fn draw_bps(&self, draw_idx: &mut u32) -> Result<u16, SimError> {
        sample_bps(draw_idx, |index| self.draw_u64(index))
    }
}

/// Fog-of-War-isolated AI PRNG stream key (`open-hex:ai-rng:v1`), statically separated from
/// authoritative `WorldState::action_seq`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AiRngKey {
    /// Campaign match seed.
    pub match_seed: u64,
    /// 1-based campaign turn number.
    pub turn: u32,
    /// Acting major power identifier.
    pub major_power_id: MajorPowerId,
    /// Acting command staff or AI role identifier.
    pub role_id: RoleId,
    /// AI-local deterministic step counter.
    pub ai_step_seq: u64,
}

impl AiRngKey {
    /// Computes 32 deterministic pseudorandom bytes for `draw_idx`.
    pub fn draw_bytes(&self, draw_idx: u32) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(AI_RNG_DOMAIN);
        hasher.update(self.match_seed.to_be_bytes());
        hasher.update(self.turn.to_be_bytes());
        write_str(&mut hasher, self.major_power_id.as_str());
        write_str(&mut hasher, self.role_id.as_str());
        hasher.update(self.ai_step_seq.to_be_bytes());
        hasher.update(draw_idx.to_be_bytes());
        hasher.finalize().into()
    }

    /// Computes a deterministic `u64` from the first 8 big-endian bytes of [`Self::draw_bytes`].
    pub fn draw_u64(&self, draw_idx: u32) -> u64 {
        first_u64_be(self.draw_bytes(draw_idx))
    }

    /// Draws an unbiased uniform integer in `0..bound` using strict-inequality rejection sampling,
    /// incrementing `*draw_idx` via `checked_add(1)` on every attempt.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::InvalidStateTransition`] when `bound == 0`, or
    /// [`SimErrorCode::IntegerOverflow`] if `*draw_idx` would overflow `u32::MAX`.
    pub fn draw_bounded_u64(&self, bound: u64, draw_idx: &mut u32) -> Result<u64, SimError> {
        sample_bounded_u64(bound, draw_idx, |index| self.draw_u64(index))
    }

    /// Draws an unbiased uniform basis-point sample in `0..BPS_SCALE`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::IntegerOverflow`] if `*draw_idx` would overflow `u32::MAX`.
    pub fn draw_bps(&self, draw_idx: &mut u32) -> Result<u16, SimError> {
        sample_bps(draw_idx, |index| self.draw_u64(index))
    }
}
