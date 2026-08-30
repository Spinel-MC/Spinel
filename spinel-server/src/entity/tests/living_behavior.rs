use crate::entity::{Damage, LivingEntity, LivingEntityBehavior};
use spinel_network::types::sound::SoundEvent;
use spinel_registry::damage_type::DamageType;
use spinel_registry::{BuiltinSoundEvent, EntityType};

#[derive(Clone, Copy)]
struct TestLivingEntityBehavior;

impl LivingEntityBehavior for TestLivingEntityBehavior {
    fn get_hurt_sound(&self, _damage: &Damage) -> Option<SoundEvent> {
        Some(SoundEvent::Id(BuiltinSoundEvent::ENTITY_ZOMBIE_HURT.id()))
    }

    fn get_death_sound(&self) -> Option<SoundEvent> {
        Some(SoundEvent::Id(BuiltinSoundEvent::ENTITY_ZOMBIE_DEATH.id()))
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
        Some(SoundEvent::Id(BuiltinSoundEvent::ENTITY_GENERIC_HURT.id()))
    );
    assert_eq!(
        entity.get_death_sound(),
        Some(SoundEvent::Id(BuiltinSoundEvent::ENTITY_GENERIC_DEATH.id()))
    );
    assert_eq!(entity.get_hurt_knockback_strength(&damage), 0.4);

    entity.set_behavior(TestLivingEntityBehavior);

    assert_eq!(
        entity.get_hurt_sound(&damage),
        Some(SoundEvent::Id(BuiltinSoundEvent::ENTITY_ZOMBIE_HURT.id()))
    );
    assert_eq!(
        entity.get_death_sound(),
        Some(SoundEvent::Id(BuiltinSoundEvent::ENTITY_ZOMBIE_DEATH.id()))
    );
    assert_eq!(entity.get_hurt_knockback_strength(&damage), 0.7);
}
