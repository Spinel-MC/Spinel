use super::state::Player;
use spinel_utils::random::vanilla_voice_pitch;

impl Player {
    pub(crate) fn get_voice_pitch(&mut self) -> f32 {
        let first_random_sample = self.random.next_float();
        let second_random_sample = self.random.next_float();
        vanilla_voice_pitch(false, first_random_sample, second_random_sample)
    }
}
