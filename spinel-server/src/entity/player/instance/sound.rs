use super::state::Player;
use crate::entity::{Damage, LivingEntityBehavior};
use spinel_network::types::sound::SoundEvent;

impl Player {
    pub fn set_behavior(&mut self, behavior: impl LivingEntityBehavior + 'static) {
        self.behavior = Box::new(behavior);
    }

    pub fn get_hurt_sound(&self, damage: &Damage) -> Option<SoundEvent> {
        self.behavior.get_hurt_sound(damage)
    }

    pub fn get_death_sound(&self) -> Option<SoundEvent> {
        self.behavior.get_death_sound()
    }

    pub(crate) fn get_voice_pitch(&mut self) -> f32 {
        let first_random_sample = self.random.next_float();
        let second_random_sample = self.random.next_float();
        self.behavior
            .get_voice_pitch(false, first_random_sample, second_random_sample)
    }

    pub fn get_hurt_knockback_strength(&self, damage: &Damage) -> f32 {
        self.behavior.get_hurt_knockback_strength(damage)
    }
}
