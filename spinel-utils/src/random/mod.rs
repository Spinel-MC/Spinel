use rand::Rng;
use std::sync::atomic::{AtomicU64, Ordering};

const VANILLA_LEGACY_RANDOM_MULTIPLIER: u64 = 25_214_903_917;
const VANILLA_LEGACY_RANDOM_ADDEND: u64 = 11;
const VANILLA_LEGACY_RANDOM_MASK: u64 = (1_u64 << 48) - 1;
const VANILLA_FLOAT_UNIT: f32 = 5.960_464_5e-8_f32;

#[derive(Clone, Debug)]
pub struct VanillaLegacyRandomSource {
    seed: u64,
}

impl VanillaLegacyRandomSource {
    pub fn from_seed(seed: i64) -> Self {
        Self {
            seed: ((seed as u64) ^ VANILLA_LEGACY_RANDOM_MULTIPLIER) & VANILLA_LEGACY_RANDOM_MASK,
        }
    }

    pub fn from_random_seed() -> Self {
        Self::from_seed(rand::rng().random::<i64>())
    }

    pub fn next_float(&mut self) -> f32 {
        self.next_bits(24) as f32 * VANILLA_FLOAT_UNIT
    }

    pub fn next_long(&mut self) -> i64 {
        ((self.next_bits(32) << 32) | self.next_bits(32)) as i64
    }

    pub fn triangle(&mut self, mean: f32, deviation: f32) -> f32 {
        mean + deviation * (self.next_float() - self.next_float())
    }

    fn next_bits(&mut self, bits: u32) -> u64 {
        self.seed = self
            .seed
            .wrapping_mul(VANILLA_LEGACY_RANDOM_MULTIPLIER)
            .wrapping_add(VANILLA_LEGACY_RANDOM_ADDEND)
            & VANILLA_LEGACY_RANDOM_MASK;

        self.seed >> (48 - bits)
    }
}

pub struct VanillaThreadSafeLegacyRandomSource {
    seed: AtomicU64,
}

impl VanillaThreadSafeLegacyRandomSource {
    pub fn from_seed(seed: i64) -> Self {
        Self {
            seed: AtomicU64::new(
                ((seed as u64) ^ VANILLA_LEGACY_RANDOM_MULTIPLIER) & VANILLA_LEGACY_RANDOM_MASK,
            ),
        }
    }

    pub fn from_random_seed() -> Self {
        Self::from_seed(rand::rng().random::<i64>())
    }

    pub fn next_long(&self) -> i64 {
        ((self.next_bits(32) << 32) | self.next_bits(32)) as i64
    }

    fn next_bits(&self, bits: u32) -> u64 {
        loop {
            let current_seed = self.seed.load(Ordering::Relaxed);
            let next_seed = current_seed
                .wrapping_mul(VANILLA_LEGACY_RANDOM_MULTIPLIER)
                .wrapping_add(VANILLA_LEGACY_RANDOM_ADDEND)
                & VANILLA_LEGACY_RANDOM_MASK;
            let seed_was_updated = self
                .seed
                .compare_exchange(
                    current_seed,
                    next_seed,
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                )
                .is_ok();
            if seed_was_updated {
                return next_seed >> (48 - bits);
            }
        }
    }
}

pub fn vanilla_voice_pitch(
    is_baby: bool,
    first_random_sample: f32,
    second_random_sample: f32,
) -> f32 {
    let base_pitch = if is_baby { 1.5 } else { 1.0 };
    base_pitch + (first_random_sample - second_random_sample) * 0.2
}

#[cfg(test)]
mod tests;
