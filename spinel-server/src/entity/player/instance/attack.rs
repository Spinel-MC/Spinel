use crate::entity::EquipmentHandler;
use spinel_registry::Attribute;

use super::state::Player;

const PLAYER_ATTACK_COOLDOWN_TICKS: f32 = 20.0;

impl Player {
    pub fn get_attack_strength_scale(&self, partial_ticks: f32) -> f32 {
        let attack_speed = self.get_attribute_value(Attribute::ATTACK_SPEED) as f32;
        if attack_speed <= 0.0 {
            return 1.0;
        }
        let attack_delay = PLAYER_ATTACK_COOLDOWN_TICKS / attack_speed;
        let attack_strength = self.attack_strength_ticker as f32 + partial_ticks;
        (attack_strength / attack_delay).clamp(0.0, 1.0)
    }

    pub fn reset_attack_strength(&mut self) {
        self.attack_strength_ticker = 0;
    }

    pub(crate) fn tick_attack_strength(&mut self) {
        self.attack_strength_ticker = self.attack_strength_ticker.saturating_add(1);
    }

    pub fn refresh_attack_strength_for_main_hand(&mut self) {
        let main_hand_material = self.get_item_in_main_hand().material().clone();
        let main_hand_item_changed = self
            .last_attack_material
            .as_ref()
            .is_some_and(|last_attack_material| last_attack_material != &main_hand_material);
        if main_hand_item_changed {
            self.reset_attack_strength();
        }
        self.last_attack_material = Some(main_hand_material);
    }
}
