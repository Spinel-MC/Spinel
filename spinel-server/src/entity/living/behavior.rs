use crate::entity::Damage;
use spinel_network::types::sound::SoundEvent;
use spinel_registry::BuiltinSoundEvent;

pub trait LivingEntityBehavior: Send {
    fn get_hurt_sound(&self, damage: &Damage) -> Option<SoundEvent> {
        Some(damage.get_default_sound(false))
    }

    fn get_death_sound(&self) -> Option<SoundEvent> {
        Some(SoundEvent::Id(BuiltinSoundEvent::ENTITY_GENERIC_DEATH.id()))
    }

    fn get_hurt_knockback_strength(&self, _damage: &Damage) -> f32 {
        0.4
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultLivingEntityBehavior;

impl LivingEntityBehavior for DefaultLivingEntityBehavior {}
