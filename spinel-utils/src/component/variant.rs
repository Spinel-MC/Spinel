use crate::component::text::TextComponent;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Default)]
pub enum ComponentType {
    #[default]
    Empty,
    Text(String),
    Translatable {
        key: String,
        fallback: Option<String>,
        args: Vec<TextComponent>,
    },
    Score {
        name: String,
        objective: String,
        value: Option<String>,
    },
    Selector {
        selector: String,
        separator: Option<Box<TextComponent>>,
    },
    Keybind(String),
    Nbt {
        nbt_path: String,
        source: NbtSource,
        interpret: bool,
        separator: Option<Box<TextComponent>>,
    },
    Object {
        contents: ObjectContents,
        fallback: Option<Box<TextComponent>>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum NbtSource {
    Block(String),
    Entity(String),
    Storage(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ObjectContents {
    Sprite(SpriteObjectContents),
    PlayerHead(PlayerHeadObjectContents),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpriteObjectContents {
    pub atlas: Option<String>,
    pub sprite: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerHeadObjectContents {
    pub name: Option<String>,
    pub id: Option<Uuid>,
    pub properties: Vec<PlayerHeadProfileProperty>,
    pub texture: Option<String>,
    pub hat: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerHeadProfileProperty {
    pub name: String,
    pub value: String,
    pub signature: Option<String>,
}
