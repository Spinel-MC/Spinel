use crate::entity::{Damage, LivingEntity, LivingEntityBehavior};
use spinel_network::types::sound::SoundEvent;
use spinel_registry::EntityType;
use spinel_registry::damage_type::DamageType;
use spinel_utils::random::{VanillaLegacyRandomSource, vanilla_voice_pitch};

#[derive(Clone, Copy)]
struct TestLivingEntityBehavior;

impl LivingEntityBehavior for TestLivingEntityBehavior {
    fn get_hurt_sound(&self, _damage: &Damage) -> Option<SoundEvent> {
        Some(SoundEvent::ENTITY_ZOMBIE_HURT)
    }

    fn get_death_sound(&self) -> Option<SoundEvent> {
        Some(SoundEvent::ENTITY_ZOMBIE_DEATH)
    }

    fn get_hurt_knockback_strength(&self, _damage: &Damage) -> f32 {
        0.7
    }
}

#[test]
fn living_entity_behavior_is_owned_by_each_instance() {
    let damage = Damage::new(DamageType::GENERIC, 1.0);
    let mut entity = LivingEntity::new(EntityType::ZOMBIE);

    assert_eq!(
        entity.get_hurt_sound(&damage),
        Some(SoundEvent::ENTITY_GENERIC_HURT)
    );
    assert_eq!(
        entity.get_death_sound(),
        Some(SoundEvent::ENTITY_GENERIC_DEATH)
    );
    assert_eq!(entity.get_hurt_knockback_strength(&damage), 0.4);

    entity.set_behavior(TestLivingEntityBehavior);

    assert_eq!(
        entity.get_hurt_sound(&damage),
        Some(SoundEvent::ENTITY_ZOMBIE_HURT)
    );
    assert_eq!(
        entity.get_death_sound(),
        Some(SoundEvent::ENTITY_ZOMBIE_DEATH)
    );
    assert_eq!(entity.get_hurt_knockback_strength(&damage), 0.7);
}

#[test]
fn living_entity_voice_pitch_matches_vanilla_random_stream() {
    let mut entity = LivingEntity::new(EntityType::ZOMBIE);
    entity.set_random_seed(42);
    let mut expected_random = VanillaLegacyRandomSource::from_seed(42);
    let expected_pitch = vanilla_voice_pitch(
        false,
        expected_random.next_float(),
        expected_random.next_float(),
    );

    assert_eq!(entity.get_voice_pitch().to_bits(), expected_pitch.to_bits());

    entity.set_baby(true);
    entity.set_random_seed(42);
    let mut expected_random = VanillaLegacyRandomSource::from_seed(42);
    let expected_pitch = vanilla_voice_pitch(
        true,
        expected_random.next_float(),
        expected_random.next_float(),
    );

    assert_eq!(entity.get_voice_pitch().to_bits(), expected_pitch.to_bits());
}
