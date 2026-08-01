use crate::component::minimessage::parser::{
    MiniMessageError, escape_known_tags, parse_minimessage, serialize_minimessage, strip_known_tags,
};
use crate::component::text::TextComponent;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MiniMessage {
    is_strict: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MiniMessageBuilder {
    is_strict: bool,
}

impl MiniMessage {
    pub const fn mini_message() -> Self {
        Self { is_strict: false }
    }

    pub const fn builder() -> MiniMessageBuilder {
        MiniMessageBuilder { is_strict: false }
    }

    pub fn deserialize(&self, input: impl AsRef<str>) -> Result<TextComponent, MiniMessageError> {
        parse_minimessage(input.as_ref(), self.is_strict)
    }

    pub fn serialize(&self, component: &TextComponent) -> String {
        serialize_minimessage(component)
    }

    pub fn escape_tags(&self, input: impl AsRef<str>) -> String {
        escape_known_tags(input.as_ref())
    }

    pub fn strip_tags(&self, input: impl AsRef<str>) -> String {
        strip_known_tags(input.as_ref())
    }

    pub const fn is_strict(&self) -> bool {
        self.is_strict
    }
}

impl Default for MiniMessage {
    fn default() -> Self {
        Self::mini_message()
    }
}

impl MiniMessageBuilder {
    pub const fn set_strict(mut self, is_strict: bool) -> Self {
        self.is_strict = is_strict;
        self
    }

    pub const fn build(self) -> MiniMessage {
        MiniMessage {
            is_strict: self.is_strict,
        }
    }
}
