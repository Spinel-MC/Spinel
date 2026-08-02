use crate::component::color::{NamedTextColor, TextColor};
use crate::component::events::{ClickEvent, HoverEntity, HoverEvent, HoverItem};
use crate::component::style::Style;
use crate::component::text::TextComponent;
use crate::component::variant::{
    ComponentType, NbtSource, ObjectContents, PlayerHeadObjectContents, SpriteObjectContents,
};
use std::error::Error;
use std::fmt::{Display, Formatter};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MiniMessageError {
    message: String,
}

#[derive(Clone, Debug, PartialEq)]
enum TagOperation {
    Open {
        name: String,
        arguments: Vec<String>,
    },
    Close(String),
}

#[derive(Clone, Debug, PartialEq)]
enum ParsedTag {
    Style(Style),
    Reset,
    Component(TextComponent),
    Gradient { colors: Vec<TextColor>, phase: f64 },
    Rainbow,
    Transition(Vec<TextColor>, f32),
    Pride(Vec<TextColor>),
    Unknown,
}

impl MiniMessageError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl Display for MiniMessageError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for MiniMessageError {}

pub fn parse_minimessage(input: &str, is_strict: bool) -> Result<TextComponent, MiniMessageError> {
    let mut cursor = 0;
    let children = parse_component_children(input, &mut cursor, None, is_strict)?;
    Ok(component_from_children(children))
}

pub fn serialize_minimessage(component: &TextComponent) -> String {
    let mut output = String::new();
    write_component(component, &mut output);
    output
}

pub fn escape_known_tags(input: &str) -> String {
    let mut escaped_input = String::new();
    for character in input.chars() {
        match character {
            '<' => escaped_input.push_str("\\<"),
            '>' => escaped_input.push_str("\\>"),
            '\\' => escaped_input.push_str("\\\\"),
            character => escaped_input.push(character),
        }
    }
    escaped_input
}

pub fn strip_known_tags(input: &str) -> String {
    let mut output = String::new();
    let mut cursor = 0;
    while cursor < input.len() {
        let Some(relative_start) = input[cursor..].find('<') else {
            output.push_str(&input[cursor..]);
            break;
        };
        let tag_start = cursor + relative_start;
        output.push_str(&input[cursor..tag_start]);
        let Some(relative_end) = input[tag_start..].find('>') else {
            output.push_str(&input[tag_start..]);
            break;
        };
        cursor = tag_start + relative_end + 1;
    }
    output
}

fn parse_component_children(
    input: &str,
    cursor: &mut usize,
    closing_name: Option<&str>,
    is_strict: bool,
) -> Result<Vec<TextComponent>, MiniMessageError> {
    let mut children = Vec::new();
    let mut literal_text = String::new();
    while *cursor < input.len() {
        if !input[*cursor..].starts_with('<') {
            push_next_character(input, cursor, &mut literal_text);
            continue;
        }
        if open_bracket_is_literal(input, *cursor) {
            literal_text.push('<');
            *cursor += 1;
            continue;
        }
        let tag_start = *cursor;
        let Some(tag_end) = find_tag_end(input, tag_start) else {
            literal_text.push_str(&input[tag_start..]);
            *cursor = input.len();
            continue;
        };
        let raw_tag = &input[tag_start + 1..tag_end];
        *cursor = tag_end + 1;
        let tag_operation = parse_tag_operation(raw_tag);
        if closes_current_tag(&tag_operation, closing_name) {
            push_literal_child(&mut children, &mut literal_text);
            return Ok(children);
        }
        if matches!(tag_operation, TagOperation::Close(_)) {
            if is_strict {
                return Err(MiniMessageError::new(format!(
                    "unexpected closing tag: {raw_tag}"
                )));
            }
            literal_text.push_str(&input[tag_start..*cursor]);
            continue;
        }
        let TagOperation::Open { name, arguments } = tag_operation else {
            unreachable!();
        };
        let parsed_tag = parse_open_tag(&name, &arguments)?;
        if matches!(parsed_tag, ParsedTag::Unknown) {
            if is_strict {
                return Err(MiniMessageError::new(format!("unknown tag: {name}")));
            }
            literal_text.push_str(&input[tag_start..*cursor]);
            continue;
        }
        push_literal_child(&mut children, &mut literal_text);
        apply_parsed_tag(input, cursor, is_strict, &mut children, name, parsed_tag)?;
    }
    if let Some(closing_name) = closing_name {
        if is_strict {
            return Err(MiniMessageError::new(format!(
                "unclosed tag: {closing_name}"
            )));
        }
    }
    push_literal_child(&mut children, &mut literal_text);
    Ok(children)
}

fn open_bracket_is_literal(input: &str, cursor: usize) -> bool {
    input[cursor..]
        .chars()
        .nth(1)
        .is_some_and(|character| character == '<' || character.is_whitespace())
}

fn apply_parsed_tag(
    input: &str,
    cursor: &mut usize,
    is_strict: bool,
    children: &mut Vec<TextComponent>,
    name: String,
    parsed_tag: ParsedTag,
) -> Result<(), MiniMessageError> {
    match parsed_tag {
        ParsedTag::Component(component) => children.push(component),
        ParsedTag::Reset => {}
        ParsedTag::Style(style) => {
            let nested_children = parse_component_children(input, cursor, Some(&name), is_strict)?;
            children.extend(apply_style_to_children(nested_children, style));
        }
        ParsedTag::Gradient { colors, phase } => {
            let nested_children = parse_component_children(input, cursor, Some(&name), is_strict)?;
            children.extend(apply_gradient_to_plain_text(nested_children, colors, phase));
        }
        ParsedTag::Rainbow => {
            let nested_children = parse_component_children(input, cursor, Some(&name), is_strict)?;
            children.extend(apply_color_sequence_to_plain_text(
                nested_children,
                rainbow_colors(),
            ));
        }
        ParsedTag::Transition(colors, phase) => {
            let nested_children = parse_component_children(input, cursor, Some(&name), is_strict)?;
            children.extend(apply_transition_to_plain_text(
                nested_children,
                colors,
                phase,
            ));
        }
        ParsedTag::Pride(colors) => {
            let nested_children = parse_component_children(input, cursor, Some(&name), is_strict)?;
            children.extend(apply_color_sequence_to_plain_text(nested_children, colors));
        }
        ParsedTag::Unknown => {}
    }
    Ok(())
}

fn parse_open_tag(name: &str, arguments: &[String]) -> Result<ParsedTag, MiniMessageError> {
    match normalized_tag_name(name).as_str() {
        "br" | "newline" => Ok(ParsedTag::Component(TextComponent::literal("\n"))),
        "reset" => Ok(ParsedTag::Reset),
        "bold" | "b" => Ok(ParsedTag::Style(style_with_bold(true))),
        "italic" | "i" | "em" => Ok(ParsedTag::Style(style_with_italic(true))),
        "underlined" | "underline" | "u" => Ok(ParsedTag::Style(style_with_underlined(true))),
        "strikethrough" | "st" => Ok(ParsedTag::Style(style_with_strikethrough(true))),
        "obfuscated" | "obf" => Ok(ParsedTag::Style(style_with_obfuscated(true))),
        "font" => Ok(ParsedTag::Style(style_with_font(required_argument(
            name, arguments, 0,
        )?))),
        "insert" | "insertion" => Ok(ParsedTag::Style(style_with_insertion(required_argument(
            name, arguments, 0,
        )?))),
        "click" => parse_click_tag(name, arguments).map(ParsedTag::Style),
        "hover" => parse_hover_tag(name, arguments).map(ParsedTag::Style),
        "key" | "keybind" => Ok(ParsedTag::Component(
            TextComponent::keybind(required_argument(name, arguments, 0)?).build(),
        )),
        "translate" | "tr" | "lang" => parse_translatable_tag(arguments),
        "translate_or" | "tr_or" | "lang_or" => parse_translatable_fallback_tag(arguments),
        "selector" | "sel" => Ok(ParsedTag::Component(
            TextComponent::selector(required_argument(name, arguments, 0)?).build(),
        )),
        "score" => parse_score_tag(arguments),
        "nbt" | "data" => parse_nbt_tag(arguments),
        "sprite" => parse_sprite_tag(arguments),
        "head" => parse_head_tag(arguments),
        "gradient" => parse_gradient_tag(arguments),
        "rainbow" => Ok(ParsedTag::Rainbow),
        "transition" => parse_transition_tag(arguments),
        "pride" => parse_pride_tag(arguments),
        tag_name => parse_color_tag(tag_name).map_or(Ok(ParsedTag::Unknown), |color| {
            Ok(ParsedTag::Style(style_with_color(color)))
        }),
    }
}

fn parse_tag_operation(raw_tag: &str) -> TagOperation {
    let trimmed_tag = raw_tag.trim();
    if let Some(name) = trimmed_tag.strip_prefix('/') {
        return TagOperation::Close(normalized_tag_name(name));
    }
    let parts = split_tag_parts(trimmed_tag);
    let name = parts.first().cloned().unwrap_or_default();
    let arguments = parts.into_iter().skip(1).collect();
    TagOperation::Open {
        name: normalized_tag_name(&name),
        arguments,
    }
}

fn split_tag_parts(tag: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current_part = String::new();
    let mut quote = None;
    let mut characters = tag.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\\' => {
                if let Some(escaped_character) = characters.next() {
                    current_part.push(escaped_character);
                }
            }
            '\'' | '"' if quote == Some(character) => quote = None,
            '\'' | '"' if quote.is_none() => quote = Some(character),
            ':' if quote.is_none() => {
                parts.push(current_part);
                current_part = String::new();
            }
            character => current_part.push(character),
        }
    }
    parts.push(current_part);
    parts
}

fn closes_current_tag(tag_operation: &TagOperation, closing_name: Option<&str>) -> bool {
    let TagOperation::Close(name) = tag_operation else {
        return false;
    };
    closing_name.is_some_and(|closing_name| tag_names_match(name, closing_name))
}

fn tag_names_match(left: &str, right: &str) -> bool {
    normalized_tag_name(left) == normalized_tag_name(right)
}

fn normalized_tag_name(name: &str) -> String {
    name.trim().to_ascii_lowercase()
}

fn required_argument(
    tag_name: &str,
    arguments: &[String],
    index: usize,
) -> Result<String, MiniMessageError> {
    arguments
        .get(index)
        .cloned()
        .filter(|argument| !argument.is_empty())
        .ok_or_else(|| MiniMessageError::new(format!("tag {tag_name} is missing argument {index}")))
}

fn namespaced_argument(
    tag_name: &str,
    arguments: &[String],
    index: usize,
) -> Result<String, MiniMessageError> {
    let first_part = required_argument(tag_name, arguments, index)?;
    let Some(second_part) = arguments.get(index + 1) else {
        return Ok(first_part);
    };
    if first_part.contains(':') || !looks_like_namespace(&first_part) {
        return Ok(first_part);
    }
    Ok(format!("{first_part}:{second_part}"))
}

fn namespaced_argument_width(arguments: &[String], index: usize) -> usize {
    let Some(first_part) = arguments.get(index) else {
        return 0;
    };
    let Some(_) = arguments.get(index + 1) else {
        return 1;
    };
    if first_part.contains(':') || !looks_like_namespace(first_part) {
        return 1;
    }
    2
}

fn looks_like_namespace(argument: &str) -> bool {
    !argument.is_empty()
        && argument
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

fn parse_click_tag(tag_name: &str, arguments: &[String]) -> Result<Style, MiniMessageError> {
    let action = required_argument(tag_name, arguments, 0)?;
    let payload = required_argument(tag_name, arguments, 1)?;
    let click_event = match normalized_tag_name(&action).as_str() {
        "open_url" => ClickEvent::OpenUrl(payload),
        "open_file" => ClickEvent::OpenFile(payload),
        "run_command" => ClickEvent::RunCommand(payload),
        "suggest_command" => ClickEvent::SuggestCommand(payload),
        "change_page" => ClickEvent::ChangePage(
            payload
                .parse()
                .map_err(|_| MiniMessageError::new("change_page payload must be an integer"))?,
        ),
        "copy_to_clipboard" => ClickEvent::CopyToClipboard(payload),
        _ => {
            return Err(MiniMessageError::new(format!(
                "unknown click action: {action}"
            )));
        }
    };
    Ok(style_with_click_event(click_event))
}

fn parse_hover_tag(tag_name: &str, arguments: &[String]) -> Result<Style, MiniMessageError> {
    let action = required_argument(tag_name, arguments, 0)?;
    let hover_event = match normalized_tag_name(&action).as_str() {
        "show_text" => HoverEvent::ShowText(Box::new(parse_minimessage(
            &required_argument(tag_name, arguments, 1)?,
            false,
        )?)),
        "show_item" => HoverEvent::ShowItem(HoverItem {
            id: namespaced_argument(tag_name, arguments, 1)?,
            count: arguments
                .get(1 + namespaced_argument_width(arguments, 1))
                .and_then(|count| count.parse().ok())
                .unwrap_or(1),
            components: Default::default(),
        }),
        "show_entity" => HoverEvent::ShowEntity(HoverEntity {
            id: namespaced_argument(tag_name, arguments, 1)?,
            uuid: Uuid::parse_str(&required_argument(
                tag_name,
                arguments,
                1 + namespaced_argument_width(arguments, 1),
            )?)
            .map_err(|_| MiniMessageError::new("show_entity uuid must be valid"))?,
            name: arguments
                .get(2 + namespaced_argument_width(arguments, 1))
                .map(|name| parse_minimessage(name, false).map(Box::new))
                .transpose()?,
        }),
        _ => {
            return Err(MiniMessageError::new(format!(
                "unknown hover action: {action}"
            )));
        }
    };
    Ok(style_with_hover_event(hover_event))
}

fn parse_translatable_tag(arguments: &[String]) -> Result<ParsedTag, MiniMessageError> {
    let key = required_argument("translate", arguments, 0)?;
    let mut builder = TextComponent::translatable(key);
    for argument in arguments.iter().skip(1) {
        builder = builder.argument(parse_minimessage(argument, false)?);
    }
    Ok(ParsedTag::Component(builder.build()))
}

fn parse_translatable_fallback_tag(arguments: &[String]) -> Result<ParsedTag, MiniMessageError> {
    let key = required_argument("translate_or", arguments, 0)?;
    let fallback = required_argument("translate_or", arguments, 1)?;
    let mut builder = TextComponent::translatable(key);
    if let ComponentType::Translatable {
        fallback: component_fallback,
        ..
    } = &mut builder.content
    {
        *component_fallback = Some(fallback);
    }
    for argument in arguments.iter().skip(2) {
        builder = builder.argument(parse_minimessage(argument, false)?);
    }
    Ok(ParsedTag::Component(builder.build()))
}

fn parse_score_tag(arguments: &[String]) -> Result<ParsedTag, MiniMessageError> {
    Ok(ParsedTag::Component(
        TextComponent::score(
            required_argument("score", arguments, 0)?,
            required_argument("score", arguments, 1)?,
        )
        .build(),
    ))
}

fn parse_nbt_tag(arguments: &[String]) -> Result<ParsedTag, MiniMessageError> {
    let nbt_path = required_argument("nbt", arguments, 0)?;
    let source_type = required_argument("nbt", arguments, 1)?;
    let source_value = required_argument("nbt", arguments, 2)?;
    let source = match normalized_tag_name(&source_type).as_str() {
        "block" => NbtSource::Block(source_value),
        "entity" => NbtSource::Entity(source_value),
        "storage" => NbtSource::Storage(source_value),
        _ => {
            return Err(MiniMessageError::new(format!(
                "unknown nbt source: {source_type}"
            )));
        }
    };
    Ok(ParsedTag::Component(
        TextComponent::nbt(nbt_path, source).build(),
    ))
}

fn parse_sprite_tag(arguments: &[String]) -> Result<ParsedTag, MiniMessageError> {
    let first_key = namespaced_argument("sprite", arguments, 0)?;
    let sprite_index = namespaced_argument_width(arguments, 0);
    let has_explicit_atlas = sprite_index < arguments.len();
    let sprite = if has_explicit_atlas {
        namespaced_argument("sprite", arguments, sprite_index)?
    } else {
        first_key.clone()
    };
    let contents = ObjectContents::Sprite(SpriteObjectContents {
        atlas: has_explicit_atlas.then_some(first_key),
        sprite,
    });
    Ok(ParsedTag::Component(
        TextComponent::object(contents).build(),
    ))
}

fn parse_head_tag(arguments: &[String]) -> Result<ParsedTag, MiniMessageError> {
    if arguments.len() > 2 {
        return Err(MiniMessageError::new("head accepts at most two arguments"));
    }
    let Some(head_input) = arguments.first() else {
        return Ok(ParsedTag::Component(
            TextComponent::object(ObjectContents::PlayerHead(empty_player_head())).build(),
        ));
    };
    let hat = parse_head_hat(arguments.get(1))?;
    if let Some(input_hat) = parse_bool_argument(head_input) {
        let mut contents = empty_player_head();
        contents.hat = input_hat;
        return Ok(ParsedTag::Component(
            TextComponent::object(ObjectContents::PlayerHead(contents)).build(),
        ));
    }
    let id = Uuid::parse_str(head_input).ok();
    let texture = id
        .is_none()
        .then(|| parse_head_texture(head_input))
        .flatten();
    let name = if id.is_none() && texture.is_none() {
        Some(parse_head_name(head_input)?)
    } else {
        None
    };
    let contents = ObjectContents::PlayerHead(PlayerHeadObjectContents {
        name,
        id,
        properties: Vec::new(),
        texture,
        hat,
    });
    Ok(ParsedTag::Component(
        TextComponent::object(contents).build(),
    ))
}

fn empty_player_head() -> PlayerHeadObjectContents {
    PlayerHeadObjectContents {
        name: None,
        id: None,
        properties: Vec::new(),
        texture: None,
        hat: true,
    }
}

fn parse_head_hat(argument: Option<&String>) -> Result<bool, MiniMessageError> {
    argument.map_or(Ok(true), |value| {
        parse_bool_argument(value).ok_or_else(|| {
            MiniMessageError::new(format!("head hat argument must be true or false: {value}"))
        })
    })
}

fn parse_bool_argument(argument: &str) -> Option<bool> {
    match normalized_tag_name(argument).as_str() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn parse_head_texture(argument: &str) -> Option<String> {
    argument.contains('/').then(|| argument.to_owned())
}

fn parse_head_name(argument: &str) -> Result<String, MiniMessageError> {
    let is_valid_player_head_name = !argument.is_empty()
        && argument.len() <= 16
        && argument
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_');
    if is_valid_player_head_name {
        return Ok(argument.to_owned());
    }
    Err(MiniMessageError::new(format!(
        "invalid player head name: {argument}"
    )))
}

fn parse_gradient_tag(arguments: &[String]) -> Result<ParsedTag, MiniMessageError> {
    let phase = arguments
        .last()
        .and_then(|argument| argument.parse::<f64>().ok())
        .unwrap_or(0.0);
    if !(-1.0..=1.0).contains(&phase) {
        return Err(MiniMessageError::new(format!(
            "gradient phase must be between -1 and 1: {phase}"
        )));
    }
    let color_arguments = if arguments
        .last()
        .is_some_and(|argument| argument.parse::<f64>().is_ok())
    {
        &arguments[..arguments.len().saturating_sub(1)]
    } else {
        arguments
    };
    Ok(ParsedTag::Gradient {
        colors: parse_color_arguments("gradient", color_arguments)?,
        phase,
    })
}

fn parse_transition_tag(arguments: &[String]) -> Result<ParsedTag, MiniMessageError> {
    let phase = arguments
        .last()
        .and_then(|argument| argument.parse::<f32>().ok())
        .unwrap_or(0.0);
    let color_arguments = if arguments
        .last()
        .is_some_and(|argument| argument.parse::<f32>().is_ok())
    {
        &arguments[..arguments.len().saturating_sub(1)]
    } else {
        arguments
    };
    Ok(ParsedTag::Transition(
        parse_color_arguments("transition", color_arguments)?,
        phase,
    ))
}

fn parse_pride_tag(arguments: &[String]) -> Result<ParsedTag, MiniMessageError> {
    let colors = match arguments.first().map(|argument| argument.as_str()) {
        Some("trans") => vec!["#5BCEFA", "#F5A9B8", "#FFFFFF", "#F5A9B8", "#5BCEFA"],
        Some("bi") => vec!["#D60270", "#9B4F96", "#0038A8"],
        Some("pan") => vec!["#FF218C", "#FFD800", "#21B1FF"],
        Some("ace") => vec!["#000000", "#A3A3A3", "#FFFFFF", "#800080"],
        _ => vec![
            "#E40303", "#FF8C00", "#FFED00", "#008026", "#24408E", "#732982",
        ],
    }
    .into_iter()
    .map(TextColor::from_hex)
    .collect();
    Ok(ParsedTag::Pride(colors))
}

fn parse_color_arguments(
    tag_name: &str,
    arguments: &[String],
) -> Result<Vec<TextColor>, MiniMessageError> {
    let colors = arguments
        .iter()
        .filter_map(|argument| parse_color_tag(argument))
        .collect::<Vec<_>>();
    if colors.is_empty() {
        return Err(MiniMessageError::new(format!("{tag_name} requires colors")));
    }
    Ok(colors)
}

fn parse_color_tag(tag_name: &str) -> Option<TextColor> {
    if tag_name.starts_with('#') && tag_name.len() == 7 {
        return Some(TextColor::from_hex(tag_name.to_owned()));
    }
    let color = match normalized_tag_name(tag_name).as_str() {
        "black" => NamedTextColor::Black,
        "dark_blue" => NamedTextColor::DarkBlue,
        "dark_green" => NamedTextColor::DarkGreen,
        "dark_aqua" => NamedTextColor::DarkAqua,
        "dark_red" => NamedTextColor::DarkRed,
        "dark_purple" => NamedTextColor::DarkPurple,
        "gold" => NamedTextColor::Gold,
        "gray" => NamedTextColor::Gray,
        "dark_gray" => NamedTextColor::DarkGray,
        "blue" => NamedTextColor::Blue,
        "green" => NamedTextColor::Green,
        "aqua" => NamedTextColor::Aqua,
        "red" => NamedTextColor::Red,
        "light_purple" => NamedTextColor::LightPurple,
        "yellow" => NamedTextColor::Yellow,
        "white" => NamedTextColor::White,
        _ => return None,
    };
    Some(TextColor::from_named(color))
}

fn style_with_color(color: TextColor) -> Style {
    let mut style = Style::empty();
    style.color = Some(color);
    style
}

fn style_with_bold(is_bold: bool) -> Style {
    let mut style = Style::empty();
    style.bold = Some(is_bold);
    style
}

fn style_with_italic(is_italic: bool) -> Style {
    let mut style = Style::empty();
    style.italic = Some(is_italic);
    style
}

fn style_with_underlined(is_underlined: bool) -> Style {
    let mut style = Style::empty();
    style.underlined = Some(is_underlined);
    style
}

fn style_with_strikethrough(is_strikethrough: bool) -> Style {
    let mut style = Style::empty();
    style.strikethrough = Some(is_strikethrough);
    style
}

fn style_with_obfuscated(is_obfuscated: bool) -> Style {
    let mut style = Style::empty();
    style.obfuscated = Some(is_obfuscated);
    style
}

fn style_with_font(font: String) -> Style {
    let mut style = Style::empty();
    style.font = Some(font);
    style
}

fn style_with_insertion(insertion: String) -> Style {
    let mut style = Style::empty();
    style.insertion = Some(insertion);
    style
}

fn style_with_click_event(click_event: ClickEvent) -> Style {
    let mut style = Style::empty();
    style.click_event = Some(click_event);
    style
}

fn style_with_hover_event(hover_event: HoverEvent) -> Style {
    let mut style = Style::empty();
    style.hover_event = Some(hover_event);
    style
}

fn apply_style_to_children(mut children: Vec<TextComponent>, style: Style) -> Vec<TextComponent> {
    children
        .iter_mut()
        .for_each(|child| child.style = style.merge_with_parent(child));
    children
}

fn apply_color_sequence_to_plain_text(
    children: Vec<TextComponent>,
    colors: Vec<TextColor>,
) -> Vec<TextComponent> {
    let plain_text = plain_text_from_children(&children);
    plain_text
        .chars()
        .enumerate()
        .map(|(character_index, character)| {
            TextComponent::text(character.to_string())
                .color(colors[character_index % colors.len()].clone())
                .build()
        })
        .collect()
}

fn apply_gradient_to_plain_text(
    children: Vec<TextComponent>,
    mut colors: Vec<TextColor>,
    phase: f64,
) -> Vec<TextComponent> {
    if phase < 0.0 {
        colors.reverse();
    }
    let normalized_phase = if phase < 0.0 { 1.0 + phase } else { phase };
    let plain_text = plain_text_from_children(&children);
    let character_count = plain_text.chars().count();
    plain_text
        .chars()
        .enumerate()
        .map(|(character_index, character)| {
            TextComponent::text(character.to_string())
                .color(gradient_color_at(
                    &colors,
                    character_index,
                    character_count,
                    normalized_phase,
                ))
                .build()
        })
        .collect()
}

fn plain_text_from_children(children: &[TextComponent]) -> String {
    let plain_text = children
        .iter()
        .map(TextComponent::to_plain_string)
        .collect::<String>();
    plain_text
}

fn gradient_color_at(
    colors: &[TextColor],
    character_index: usize,
    character_count: usize,
    phase: f64,
) -> TextColor {
    let color_count = colors.len();
    let multiplier = if character_count == 1 {
        0.0
    } else {
        (color_count - 1) as f64 / (character_count - 1) as f64
    };
    let color_phase = phase * (color_count - 1) as f64;
    let position = character_index as f64 * multiplier + color_phase;
    let low_index = position.floor() as usize % color_count;
    let high_index = position.ceil() as usize % color_count;
    let interpolation = position - position.floor();
    interpolate_text_color(interpolation, &colors[low_index], &colors[high_index])
}

fn interpolate_text_color(interpolation: f64, lower: &TextColor, upper: &TextColor) -> TextColor {
    let Some(lower_rgb) = lower.to_rgb() else {
        return lower.clone();
    };
    let Some(upper_rgb) = upper.to_rgb() else {
        return upper.clone();
    };
    let red = interpolate_color_channel(interpolation, lower_rgb.get_red(), upper_rgb.get_red());
    let green =
        interpolate_color_channel(interpolation, lower_rgb.get_green(), upper_rgb.get_green());
    let blue = interpolate_color_channel(interpolation, lower_rgb.get_blue(), upper_rgb.get_blue());
    TextColor::from_hex(format!("#{red:02x}{green:02x}{blue:02x}"))
}

fn interpolate_color_channel(interpolation: f64, lower: u8, upper: u8) -> u8 {
    (lower as f64 + interpolation.clamp(0.0, 1.0) * (upper as f64 - lower as f64)).round() as u8
}

fn apply_transition_to_plain_text(
    children: Vec<TextComponent>,
    colors: Vec<TextColor>,
    phase: f32,
) -> Vec<TextComponent> {
    let color_index = ((phase.clamp(0.0, 1.0) * colors.len() as f32).floor() as usize)
        .min(colors.len().saturating_sub(1));
    let color = colors[color_index].clone();
    apply_style_to_children(children, style_with_color(color))
}

fn rainbow_colors() -> Vec<TextColor> {
    [
        NamedTextColor::Red,
        NamedTextColor::Gold,
        NamedTextColor::Yellow,
        NamedTextColor::Green,
        NamedTextColor::Aqua,
        NamedTextColor::Blue,
        NamedTextColor::LightPurple,
    ]
    .into_iter()
    .map(TextColor::from_named)
    .collect()
}

fn component_from_children(children: Vec<TextComponent>) -> TextComponent {
    let mut children = children.into_iter();
    let Some(mut first_child) = children.next() else {
        return TextComponent::literal("");
    };
    let remaining_children = children.collect::<Vec<_>>();
    if remaining_children.is_empty() {
        return first_child;
    }
    if child_can_own_root_component(&first_child) {
        first_child.extra = remaining_children;
        return first_child;
    }
    let mut component = TextComponent::empty();
    component.extra.push(first_child);
    component.extra.extend(remaining_children);
    component
}

fn child_can_own_root_component(component: &TextComponent) -> bool {
    matches!(component.content, ComponentType::Text(_))
        && component.style == Style::empty()
        && component.extra.is_empty()
}

fn push_literal_child(children: &mut Vec<TextComponent>, literal_text: &mut String) {
    if literal_text.is_empty() {
        return;
    }
    children.push(TextComponent::literal(std::mem::take(literal_text)));
}

fn push_next_character(input: &str, cursor: &mut usize, literal_text: &mut String) {
    let Some(character) = input[*cursor..].chars().next() else {
        return;
    };
    if character == '\\' {
        *cursor += character.len_utf8();
        let Some(escaped_character) = input[*cursor..].chars().next() else {
            literal_text.push(character);
            return;
        };
        literal_text.push(escaped_character);
        *cursor += escaped_character.len_utf8();
        return;
    }
    literal_text.push(character);
    *cursor += character.len_utf8();
}

fn find_tag_end(input: &str, tag_start: usize) -> Option<usize> {
    let mut quote = None;
    let mut escaped = false;
    for (relative_index, character) in input[tag_start + 1..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match character {
            '\\' => escaped = true,
            '\'' | '"' if quote == Some(character) => quote = None,
            '\'' | '"' if quote.is_none() => quote = Some(character),
            '>' if quote.is_none() => return Some(tag_start + 1 + relative_index),
            _ => {}
        }
    }
    None
}

fn write_component(component: &TextComponent, output: &mut String) {
    let mut content_output = String::new();
    write_component_content(component, &mut content_output);
    for child in &component.extra {
        write_component(child, &mut content_output);
    }
    write_styled_content(&component.style, &content_output, output);
}

fn write_component_content(component: &TextComponent, output: &mut String) {
    match &component.content {
        ComponentType::Empty => {}
        ComponentType::Text(text) => output.push_str(&escape_known_tags(text)),
        ComponentType::Translatable {
            key,
            fallback,
            args,
        } => {
            output.push_str("<translate");
            output.push(':');
            output.push_str(key);
            if let Some(fallback) = fallback {
                output.push(':');
                output.push_str(fallback);
            }
            for argument in args {
                output.push(':');
                write_component(argument, output);
            }
            output.push('>');
        }
        ComponentType::Score {
            name, objective, ..
        } => {
            output.push_str("<score:");
            output.push_str(name);
            output.push(':');
            output.push_str(objective);
            output.push('>');
        }
        ComponentType::Selector { selector, .. } => {
            output.push_str("<selector:");
            output.push_str(selector);
            output.push('>');
        }
        ComponentType::Keybind(key) => {
            output.push_str("<key:");
            output.push_str(key);
            output.push('>');
        }
        ComponentType::Nbt {
            nbt_path, source, ..
        } => write_nbt_component(nbt_path, source, output),
        ComponentType::Object { contents, fallback } => {
            write_object_contents(contents, output);
            if let Some(fallback) = fallback {
                write_component(fallback, output);
            }
        }
    }
}

fn write_nbt_component(nbt_path: &str, source: &NbtSource, output: &mut String) {
    output.push_str("<nbt:");
    output.push_str(nbt_path);
    match source {
        NbtSource::Block(block) => {
            output.push_str(":block:");
            output.push_str(block);
        }
        NbtSource::Entity(entity) => {
            output.push_str(":entity:");
            output.push_str(entity);
        }
        NbtSource::Storage(storage) => {
            output.push_str(":storage:");
            output.push_str(storage);
        }
    }
    output.push('>');
}

fn write_object_contents(contents: &ObjectContents, output: &mut String) {
    match contents {
        ObjectContents::Sprite(sprite) => {
            output.push_str("<sprite:");
            output.push_str(&sprite.sprite);
            if let Some(atlas) = &sprite.atlas {
                output.push(':');
                output.push_str(atlas);
            }
            output.push('>');
        }
        ObjectContents::PlayerHead(player_head) => {
            output.push_str("<head:");
            output.push_str(player_head.name.as_deref().unwrap_or("player"));
            if let Some(id) = player_head.id {
                output.push(':');
                output.push_str(&id.to_string());
            }
            if let Some(texture) = &player_head.texture {
                output.push(':');
                output.push_str(texture);
            }
            output.push('>');
        }
    }
}

fn write_styled_content(style: &Style, content: &str, output: &mut String) {
    let mut wrapped_content = content.to_owned();
    if let Some(color) = &style.color {
        wrapped_content = wrap_tag(&color_tag(color), &wrapped_content);
    }
    wrapped_content = wrap_bool_tag(style.bold, "bold", &wrapped_content);
    wrapped_content = wrap_bool_tag(style.italic, "italic", &wrapped_content);
    wrapped_content = wrap_bool_tag(style.underlined, "underlined", &wrapped_content);
    wrapped_content = wrap_bool_tag(style.strikethrough, "strikethrough", &wrapped_content);
    wrapped_content = wrap_bool_tag(style.obfuscated, "obfuscated", &wrapped_content);
    if let Some(font) = &style.font {
        wrapped_content = wrap_tag(&format!("font:{font}"), &wrapped_content);
    }
    if let Some(insertion) = &style.insertion {
        wrapped_content = wrap_tag(&format!("insert:{insertion}"), &wrapped_content);
    }
    if let Some(click_event) = &style.click_event {
        wrapped_content = wrap_tag(&click_tag(click_event), &wrapped_content);
    }
    if let Some(hover_event) = &style.hover_event {
        wrapped_content = wrap_tag(&hover_tag(hover_event), &wrapped_content);
    }
    output.push_str(&wrapped_content);
}

fn wrap_bool_tag(style_state: Option<bool>, tag_name: &str, content: &str) -> String {
    if style_state.unwrap_or(false) {
        return wrap_tag(tag_name, content);
    }
    content.to_owned()
}

fn wrap_tag(tag_name: &str, content: &str) -> String {
    format!("<{tag_name}>{content}</{tag_name}>")
}

fn color_tag(color: &TextColor) -> String {
    match color {
        TextColor::Named(named_color) => named_color.as_str().to_owned(),
        TextColor::Hex(hex) => hex.clone(),
    }
}

fn click_tag(click_event: &ClickEvent) -> String {
    match click_event {
        ClickEvent::OpenUrl(url) => format!("click:open_url:{url}"),
        ClickEvent::OpenFile(path) => format!("click:open_file:{path}"),
        ClickEvent::RunCommand(command) => format!("click:run_command:{command}"),
        ClickEvent::SuggestCommand(command) => format!("click:suggest_command:{command}"),
        ClickEvent::ChangePage(page) => format!("click:change_page:{page}"),
        ClickEvent::CopyToClipboard(value) => format!("click:copy_to_clipboard:{value}"),
        ClickEvent::ShowDialog(_) => "click:show_dialog".to_owned(),
        ClickEvent::Custom { id, .. } => format!("click:custom:{id}"),
    }
}

fn hover_tag(hover_event: &HoverEvent) -> String {
    match hover_event {
        HoverEvent::ShowText(component) => {
            format!("hover:show_text:{}", serialize_minimessage(component))
        }
        HoverEvent::ShowItem(item) => format!("hover:show_item:{}:{}", item.id, item.count),
        HoverEvent::ShowEntity(entity) => {
            format!("hover:show_entity:{}:{}", entity.id, entity.uuid)
        }
    }
}
