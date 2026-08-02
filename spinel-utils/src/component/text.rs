use crate::component::builder::ComponentBuilder;
use crate::component::color::TextColor;
use crate::component::events::{ClickEvent, HoverEntity, HoverEvent, HoverItem};
use crate::component::style::Style;
use crate::component::variant::{ComponentType, NbtSource, ObjectContents};
use spinel_nbt::{Nbt, NbtCompound};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextComponent {
    pub content: ComponentType,
    pub style: Style,
    pub extra: Vec<TextComponent>,
}

impl TextComponent {
    pub fn empty() -> TextComponent {
        Self {
            content: ComponentType::Empty,
            style: Style::empty(),
            extra: Vec::new(),
        }
    }

    pub fn literal(text: impl Into<String>) -> Self {
        ComponentBuilder::new(text).build()
    }

    pub fn literal_with_color(text: impl Into<String>, color: TextColor) -> Self {
        ComponentBuilder::new(text).color(color).build()
    }

    pub fn text(content: impl Into<String>) -> ComponentBuilder {
        ComponentBuilder::new(content)
    }

    pub fn translatable(key: impl Into<String>) -> ComponentBuilder {
        ComponentBuilder::from_content(ComponentType::Translatable {
            key: key.into(),
            fallback: None,
            args: Vec::new(),
        })
    }

    pub fn keybind(key: impl Into<String>) -> ComponentBuilder {
        ComponentBuilder::from_content(ComponentType::Keybind(key.into()))
    }

    pub fn selector(selector: impl Into<String>) -> ComponentBuilder {
        ComponentBuilder::from_content(ComponentType::Selector {
            selector: selector.into(),
            separator: None,
        })
    }

    pub fn score(name: impl Into<String>, objective: impl Into<String>) -> ComponentBuilder {
        ComponentBuilder::from_content(ComponentType::Score {
            name: name.into(),
            objective: objective.into(),
            value: None,
        })
    }

    pub fn nbt(nbt_path: impl Into<String>, source: NbtSource) -> ComponentBuilder {
        ComponentBuilder::from_content(ComponentType::Nbt {
            nbt_path: nbt_path.into(),
            source,
            interpret: false,
            separator: None,
        })
    }

    pub fn object(contents: ObjectContents) -> ComponentBuilder {
        ComponentBuilder::object(contents)
    }

    pub fn click_event(&self) -> Option<&ClickEvent> {
        self.style.click_event.as_ref()
    }

    pub fn hover_event(&self) -> Option<&HoverEvent> {
        self.style.hover_event.as_ref()
    }

    pub fn to_json_string(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{\"text\":\"\"}".to_owned())
    }

    pub fn to_plain_string(&self) -> String {
        let mut builder = String::new();
        self.write_plain_string(&mut builder);
        builder
    }

    pub fn to_legacy_string(&self) -> String {
        let mut builder = String::new();
        self.write_legacy_string(&mut builder, &Style::empty());
        builder
    }

    pub fn to_ansi_string(&self) -> String {
        let mut builder = String::new();
        let mut terminal_has_ansi_codes = false;
        self.write_ansi_string(&mut builder, &Style::empty(), &mut terminal_has_ansi_codes);
        if terminal_has_ansi_codes {
            builder.push_str("\x1b[0m");
        }
        builder
    }

    pub fn to_ansi(&self) -> String {
        self.to_ansi_string()
    }

    pub fn to_nbt_compound(&self) -> spinel_nbt::NbtCompound {
        self.to_network_nbt_compound()
    }

    fn to_network_nbt_compound(&self) -> NbtCompound {
        let mut compound = NbtCompound::new();
        self.insert_network_nbt_content(&mut compound);
        self.insert_network_nbt_children(&mut compound);
        self.insert_network_nbt_style(&mut compound);
        compound
    }

    fn insert_network_nbt_content(&self, compound: &mut NbtCompound) {
        match &self.content {
            ComponentType::Empty => {
                compound.insert("type".to_owned(), "text");
                compound.insert("text".to_owned(), "");
            }
            ComponentType::Text(text) => {
                compound.insert("type".to_owned(), "text");
                compound.insert("text".to_owned(), text.clone());
            }
            ComponentType::Translatable {
                key,
                fallback,
                args,
            } => {
                compound.insert("type".to_owned(), "translatable");
                compound.insert("translate".to_owned(), key.clone());
                if let Some(fallback) = fallback {
                    compound.insert("fallback".to_owned(), fallback.clone());
                }
                if !args.is_empty() {
                    compound.insert("with".to_owned(), component_nbt_list(args));
                }
            }
            ComponentType::Score {
                name,
                objective,
                value,
            } => {
                let mut score = NbtCompound::new();
                score.insert("name".to_owned(), name.clone());
                score.insert("objective".to_owned(), objective.clone());
                if let Some(value) = value {
                    score.insert("value".to_owned(), value.clone());
                }
                compound.insert("type".to_owned(), "score");
                compound.insert("score".to_owned(), score);
            }
            ComponentType::Selector {
                selector,
                separator,
            } => {
                compound.insert("type".to_owned(), "selector");
                compound.insert("selector".to_owned(), selector.clone());
                if let Some(separator) = separator {
                    compound.insert("separator".to_owned(), separator.to_network_nbt_compound());
                }
            }
            ComponentType::Keybind(key) => {
                compound.insert("type".to_owned(), "keybind");
                compound.insert("keybind".to_owned(), key.clone());
            }
            ComponentType::Nbt {
                nbt_path,
                source,
                interpret,
                separator,
            } => {
                compound.insert("type".to_owned(), "nbt");
                compound.insert("nbt".to_owned(), nbt_path.clone());
                insert_network_nbt_source(compound, source);
                if *interpret {
                    compound.insert("interpret".to_owned(), true);
                }
                if let Some(separator) = separator {
                    compound.insert("separator".to_owned(), separator.to_network_nbt_compound());
                }
            }
            ComponentType::Object { contents, fallback } => {
                compound.insert("type".to_owned(), "object");
                insert_network_object_contents(compound, contents);
                if let Some(fallback) = fallback {
                    compound.insert("fallback".to_owned(), fallback.to_network_nbt_compound());
                }
            }
        }
    }

    fn insert_network_nbt_children(&self, compound: &mut NbtCompound) {
        if self.extra.is_empty() {
            return;
        }
        compound.insert("extra".to_owned(), component_nbt_list(&self.extra));
    }

    fn insert_network_nbt_style(&self, compound: &mut NbtCompound) {
        if let Some(color) = &self.style.color {
            compound.insert("color".to_owned(), color_nbt_string(color));
        }
        if let Some(shadow_color) = self.style.shadow_color {
            compound.insert("shadow_color".to_owned(), shadow_color.get_value());
        }
        if let Some(is_bold) = self.style.bold {
            compound.insert("bold".to_owned(), is_bold);
        }
        if let Some(is_italic) = self.style.italic {
            compound.insert("italic".to_owned(), is_italic);
        }
        if let Some(is_underlined) = self.style.underlined {
            compound.insert("underlined".to_owned(), is_underlined);
        }
        if let Some(is_strikethrough) = self.style.strikethrough {
            compound.insert("strikethrough".to_owned(), is_strikethrough);
        }
        if let Some(is_obfuscated) = self.style.obfuscated {
            compound.insert("obfuscated".to_owned(), is_obfuscated);
        }
        if let Some(click_event) = &self.style.click_event {
            compound.insert("click_event".to_owned(), click_event_nbt(click_event));
        }
        if let Some(hover_event) = &self.style.hover_event {
            compound.insert("hover_event".to_owned(), hover_event_nbt(hover_event));
        }
        if let Some(insertion) = &self.style.insertion {
            compound.insert("insertion".to_owned(), insertion.clone());
        }
        if let Some(font) = &self.style.font {
            compound.insert("font".to_owned(), font.clone());
        }
        for (field_name, field_value) in &self.style.unmodeled_fields {
            if let Some(field_nbt) = spinel_nbt::json_to_nbt(field_value.clone()) {
                compound.insert(field_name.clone(), field_nbt);
            }
        }
    }

    fn write_plain_string(&self, builder: &mut String) {
        if let ComponentType::Text(text) = &self.content {
            builder.push_str(text);
        }
        for child in &self.extra {
            child.write_plain_string(builder);
        }
    }

    fn write_legacy_string(&self, builder: &mut String, parent_style: &Style) {
        let current_style = parent_style.merge_with_parent(self);
        builder.push_str(&current_style.to_legacy_codes());
        if let ComponentType::Text(text) = &self.content {
            builder.push_str(text);
        }
        for child in &self.extra {
            child.write_legacy_string(builder, &current_style);
        }
    }

    fn write_ansi_string(
        &self,
        builder: &mut String,
        parent_style: &Style,
        terminal_has_ansi_codes: &mut bool,
    ) {
        let current_style = parent_style.merge_with_parent(self);
        let ansi_codes = current_style.to_ansi_codes();
        if ansi_codes.is_empty() {
            reset_ansi_style_if_needed(builder, terminal_has_ansi_codes);
        } else {
            if *terminal_has_ansi_codes {
                builder.push_str("\x1b[0m");
            }
            builder.push_str(&ansi_codes);
            *terminal_has_ansi_codes = true;
        }
        if let ComponentType::Text(text) = &self.content {
            builder.push_str(text);
        }
        for child in &self.extra {
            child.write_ansi_string(builder, &current_style, terminal_has_ansi_codes);
        }
    }
}

fn color_nbt_string(color: &TextColor) -> String {
    match color {
        TextColor::Named(named_color) => named_color.as_str().to_owned(),
        TextColor::Hex(hex) => hex.clone(),
    }
}

fn component_nbt_list(components: &[TextComponent]) -> Nbt {
    Nbt::List(
        components
            .iter()
            .map(|component| Nbt::Compound(component.to_network_nbt_compound()))
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    )
}

fn insert_network_nbt_source(compound: &mut NbtCompound, source: &NbtSource) {
    match source {
        NbtSource::Block(block) => compound.insert("block".to_owned(), block.clone()),
        NbtSource::Entity(entity) => compound.insert("entity".to_owned(), entity.clone()),
        NbtSource::Storage(storage) => compound.insert("storage".to_owned(), storage.clone()),
    }
}

fn insert_network_object_contents(compound: &mut NbtCompound, contents: &ObjectContents) {
    match contents {
        ObjectContents::Sprite(sprite) => {
            if let Some(atlas) = &sprite.atlas {
                compound.insert("atlas".to_owned(), atlas.clone());
            }
            compound.insert("sprite".to_owned(), sprite.sprite.clone());
        }
        ObjectContents::PlayerHead(player_head) => {
            let mut player = NbtCompound::new();
            if let Some(name) = &player_head.name {
                player.insert("name".to_owned(), name.clone());
            }
            if let Some(id) = player_head.id {
                player.insert("id".to_owned(), id.to_string());
            }
            if !player_head.properties.is_empty() {
                let properties = player_head
                    .properties
                    .iter()
                    .map(|property| {
                        let mut property_nbt = NbtCompound::new();
                        property_nbt.insert("name".to_owned(), property.name.clone());
                        property_nbt.insert("value".to_owned(), property.value.clone());
                        if let Some(signature) = &property.signature {
                            property_nbt.insert("signature".to_owned(), signature.clone());
                        }
                        Nbt::Compound(property_nbt)
                    })
                    .collect::<Vec<_>>()
                    .into_boxed_slice();
                player.insert("properties".to_owned(), Nbt::List(properties));
            }
            if let Some(texture) = &player_head.texture {
                player.insert("body".to_owned(), texture.clone());
            }
            compound.insert("player".to_owned(), player);
            if !player_head.hat {
                compound.insert("hat".to_owned(), false);
            }
        }
    }
}

fn click_event_nbt(click_event: &ClickEvent) -> NbtCompound {
    let mut compound = NbtCompound::new();
    match click_event {
        ClickEvent::OpenUrl(url) => {
            insert_click_string_payload(&mut compound, "open_url", "url", url)
        }
        ClickEvent::OpenFile(path) => {
            insert_click_string_payload(&mut compound, "open_file", "path", path)
        }
        ClickEvent::RunCommand(command) => {
            insert_click_string_payload(&mut compound, "run_command", "command", command)
        }
        ClickEvent::SuggestCommand(command) => {
            insert_click_string_payload(&mut compound, "suggest_command", "command", command)
        }
        ClickEvent::ChangePage(page) => {
            compound.insert("action".to_owned(), "change_page");
            compound.insert("page".to_owned(), *page);
        }
        ClickEvent::CopyToClipboard(value) => {
            insert_click_string_payload(&mut compound, "copy_to_clipboard", "value", value)
        }
        ClickEvent::ShowDialog(dialog) => {
            compound.insert("action".to_owned(), "show_dialog");
            compound.insert("dialog".to_owned(), dialog.clone());
        }
        ClickEvent::Custom { id, payload } => {
            compound.insert("action".to_owned(), "custom");
            compound.insert("id".to_owned(), id.clone());
            compound.insert("payload".to_owned(), payload.clone());
        }
    }
    compound
}

fn insert_click_string_payload(
    compound: &mut NbtCompound,
    action: &str,
    payload_name: &str,
    payload: &str,
) {
    compound.insert("action".to_owned(), action);
    compound.insert(payload_name.to_owned(), payload.to_owned());
}

fn hover_event_nbt(hover_event: &HoverEvent) -> NbtCompound {
    let mut compound = NbtCompound::new();
    match hover_event {
        HoverEvent::ShowText(component) => {
            compound.insert("action".to_owned(), "show_text");
            compound.insert("value".to_owned(), component.to_network_nbt_compound());
        }
        HoverEvent::ShowItem(item) => insert_hover_item_nbt(&mut compound, item),
        HoverEvent::ShowEntity(entity) => insert_hover_entity_nbt(&mut compound, entity),
    }
    compound
}

fn insert_hover_item_nbt(compound: &mut NbtCompound, item: &HoverItem) {
    compound.insert("action".to_owned(), "show_item");
    compound.insert("id".to_owned(), item.id.clone());
    if item.count != 1 {
        compound.insert("count".to_owned(), item.count);
    }
    if !item.components.is_empty() {
        compound.insert("components".to_owned(), item.components.clone());
    }
}

fn insert_hover_entity_nbt(compound: &mut NbtCompound, entity: &HoverEntity) {
    compound.insert("action".to_owned(), "show_entity");
    compound.insert("id".to_owned(), entity.id.clone());
    compound.insert("uuid".to_owned(), entity.uuid.to_string());
    if let Some(name) = &entity.name {
        compound.insert("name".to_owned(), name.to_network_nbt_compound());
    }
}

fn reset_ansi_style_if_needed(builder: &mut String, terminal_has_ansi_codes: &mut bool) {
    if *terminal_has_ansi_codes {
        builder.push_str("\x1b[0m");
        *terminal_has_ansi_codes = false;
    }
}

impl From<&str> for TextComponent {
    fn from(value: &str) -> Self {
        Self::literal(value)
    }
}

impl From<String> for TextComponent {
    fn from(value: String) -> Self {
        Self::literal(value)
    }
}
