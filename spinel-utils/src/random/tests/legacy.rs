use super::super::{
    VanillaLegacyRandomSource, VanillaThreadSafeLegacyRandomSource, vanilla_voice_pitch,
};

const RANDOM_MULTIPLIER: u64 = 25_214_903_917;
const RANDOM_ADDEND: u64 = 11;
const RANDOM_MASK: u64 = (1_u64 << 48) - 1;
const FLOAT_UNIT: f32 = 5.960_464_5e-8_f32;

#[test]
fn vanilla_legacy_random_source_matches_java_float_sequence() {
    let mut actual_random = VanillaLegacyRandomSource::from_seed(1_234_567);
    let mut expected_random = ReferenceLegacyRandom::from_seed(1_234_567);

    (0..8).for_each(|_| assert_eq!(actual_random.next_float(), expected_random.next_float()));
}

#[test]
fn vanilla_thread_safe_legacy_random_source_matches_java_long_sequence() {
    let actual_random = VanillaThreadSafeLegacyRandomSource::from_seed(1_234_567);
    let mut expected_random = ReferenceLegacyRandom::from_seed(1_234_567);

    (0..8).for_each(|_| assert_eq!(actual_random.next_long(), expected_random.next_long()));
}

#[test]
fn vanilla_voice_pitch_matches_living_entity_formula() {
    assert_eq!(
        vanilla_voice_pitch(false, 0.25, 0.75).to_bits(),
        0.9f32.to_bits()
    );
    assert_eq!(
        vanilla_voice_pitch(true, 0.25, 0.75).to_bits(),
        1.4f32.to_bits()
    );
}

struct ReferenceLegacyRandom {
    seed: u64,
}

impl ReferenceLegacyRandom {
    fn from_seed(seed: i64) -> Self {
        Self {
            seed: ((seed as u64) ^ RANDOM_MULTIPLIER) & RANDOM_MASK,
        }
    }

    fn next_float(&mut self) -> f32 {
        self.next_bits(24) as f32 * FLOAT_UNIT
    }

    fn next_long(&mut self) -> i64 {
        ((self.next_bits(32) << 32) | self.next_bits(32)) as i64
    }

    fn next_bits(&mut self, bits: u32) -> u64 {
        self.seed = self
            .seed
            .wrapping_mul(RANDOM_MULTIPLIER)
            .wrapping_add(RANDOM_ADDEND)
            & RANDOM_MASK;
        self.seed >> (48 - bits)
    }
}
