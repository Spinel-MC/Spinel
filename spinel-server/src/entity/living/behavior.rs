use crate::entity::Damage;
use spinel_network::types::sound::SoundEvent;
use spinel_utils::random::vanilla_voice_pitch;

pub trait LivingEntityBehavior: Send {
    fn get_hurt_sound(&self, damage: &Damage) -> Option<SoundEvent> {
        Some(damage.get_default_sound(false))
    }

    fn get_death_sound(&self) -> Option<SoundEvent> {
        Some(SoundEvent::ENTITY_GENERIC_DEATH)
    }

    fn get_voice_pitch(
        &self,
        is_baby: bool,
        first_random_sample: f32,
        second_random_sample: f32,
    ) -> f32 {
        vanilla_voice_pitch(is_baby, first_random_sample, second_random_sample)
    }

    fn get_hurt_knockback_strength(&self, _damage: &Damage) -> f32 {
        0.4
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultLivingEntityBehavior;

impl LivingEntityBehavior for DefaultLivingEntityBehavior {}

#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultPlayerEntityBehavior;

impl LivingEntityBehavior for DefaultPlayerEntityBehavior {
    fn get_hurt_sound(&self, damage: &Damage) -> Option<SoundEvent> {
        Some(damage.get_default_sound(true))
    }

    fn get_death_sound(&self) -> Option<SoundEvent> {
        Some(SoundEvent::ENTITY_PLAYER_DEATH)
    }

    fn get_voice_pitch(
        &self,
        _is_baby: bool,
        _first_random_sample: f32,
        _second_random_sample: f32,
    ) -> f32 {
        1.0
    }
}
