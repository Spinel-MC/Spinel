use crate::component::color::{NamedTextColor, TextColor};
use crate::component::events::{ClickEvent, HoverEntity, HoverEvent, HoverItem};
use crate::component::minimessage::MiniMessage;
use crate::component::style::ShadowColor;
use crate::component::text::TextComponent;
use crate::component::variant::{
    ObjectContents, PlayerHeadObjectContents, PlayerHeadProfileProperty, SpriteObjectContents,
};
use serde_json::json;
use spinel_nbt::{Nbt, NbtCompound};
use uuid::Uuid;

#[test]
fn text_component_accepts_string_and_str() {
    let borrowed = TextComponent::text("borrowed").build();
    let owned = TextComponent::text("owned".to_owned()).build();

    assert_eq!(borrowed.to_plain_string(), "borrowed");
    assert_eq!(owned.to_plain_string(), "owned");
}

#[test]
fn component_serializes_rich_json() {
    let component = TextComponent::text("click")
        .color(TextColor::from_named(NamedTextColor::Aqua))
        .shadow_color(ShadowColor::new(-43691))
        .click_event(ClickEvent::RunCommand("/help".to_owned()))
        .hover_event(HoverEvent::ShowText(Box::new(TextComponent::from("hover"))))
        .insertion("inserted")
        .append(TextComponent::keybind("key.jump").build())
        .build();
    let value = serde_json::to_value(component).unwrap();

    assert_eq!(value["text"], json!("click"));
    assert_eq!(value["color"], json!("aqua"));
    assert_eq!(value["shadow_color"], json!(-43691));
    assert_eq!(value["click_event"]["action"], json!("run_command"));
    assert_eq!(value["click_event"]["command"], json!("/help"));
    assert_eq!(value["hover_event"]["action"], json!("show_text"));
    assert_eq!(value["hover_event"]["value"], json!("hover"));
    assert_eq!(value["insertion"], json!("inserted"));
    assert_eq!(value["extra"][0]["keybind"], json!("key.jump"));
}

#[test]
fn component_preserves_shadow_color_through_json_and_nbt() {
    let component: TextComponent = serde_json::from_value(json!({
        "text": "mud",
        "color": "gold",
        "shadow_color": -43691
    }))
    .unwrap();
    let json_value = serde_json::to_value(component.clone()).unwrap();
    let nbt_value = spinel_nbt::nbt_to_json(Nbt::Compound(component.to_nbt_compound()));

    assert_eq!(json_value["shadow_color"], json!(-43691));
    assert_eq!(nbt_value["shadow_color"], json!(-43691));
}

#[test]
fn component_preserves_unmodeled_fields_through_json_and_nbt() {
    let component: TextComponent = serde_json::from_value(json!({
        "type": "text",
        "text": "future",
        "future_style": {
            "enabled": true
        }
    }))
    .unwrap();
    let json_value = serde_json::to_value(component.clone()).unwrap();
    let nbt_value = spinel_nbt::nbt_to_json(Nbt::Compound(component.to_nbt_compound()));

    assert_eq!(json_value["future_style"]["enabled"], json!(true));
    assert_eq!(nbt_value["type"], json!("text"));
    assert_eq!(nbt_value["future_style"]["enabled"], json!(true));
}

#[test]
fn component_serializes_minestom_click_event_payload_fields() {
    let mut custom_payload = NbtCompound::new();
    custom_payload.insert("confirmed".to_owned(), Nbt::Byte(1));
    let click_events = [
        (
            ClickEvent::OpenUrl("https://example.com".to_owned()),
            json!({"action": "open_url", "url": "https://example.com"}),
        ),
        (
            ClickEvent::OpenFile("C:/tmp/file.txt".to_owned()),
            json!({"action": "open_file", "path": "C:/tmp/file.txt"}),
        ),
        (
            ClickEvent::RunCommand("/help".to_owned()),
            json!({"action": "run_command", "command": "/help"}),
        ),
        (
            ClickEvent::SuggestCommand("/op".to_owned()),
            json!({"action": "suggest_command", "command": "/op"}),
        ),
        (
            ClickEvent::ChangePage(4),
            json!({"action": "change_page", "page": 4}),
        ),
        (
            ClickEvent::CopyToClipboard("copy".to_owned()),
            json!({"action": "copy_to_clipboard", "value": "copy"}),
        ),
        (
            ClickEvent::ShowDialog(Nbt::String("minecraft:quick_actions".to_owned())),
            json!({"action": "show_dialog", "dialog": "minecraft:quick_actions"}),
        ),
        (
            ClickEvent::Custom {
                id: "minecraft:test".to_owned(),
                payload: Nbt::Compound(custom_payload),
            },
            json!({"action": "custom", "id": "minecraft:test", "payload": {"confirmed": true}}),
        ),
    ];

    for (click_event, expected) in click_events {
        let component = TextComponent::text("click")
            .click_event(click_event)
            .build();
        let value = serde_json::to_value(component).unwrap();

        assert_eq!(value["click_event"], expected);
        assert!(value.get("clickEvent").is_none());
        assert!(value["click_event"].get("contents").is_none());
    }
}

#[test]
fn component_deserializes_modern_and_legacy_click_event_payloads() {
    let modern_component: TextComponent = serde_json::from_value(json!({
        "text": "click",
        "click_event": {
            "action": "suggest_command",
            "command": "/op"
        }
    }))
    .unwrap();
    let legacy_component: TextComponent = serde_json::from_value(json!({
        "text": "click",
        "clickEvent": {
            "action": "suggest_command",
            "value": "/op"
        }
    }))
    .unwrap();

    assert_eq!(
        modern_component.click_event(),
        Some(&ClickEvent::SuggestCommand("/op".to_owned()))
    );
    assert_eq!(
        legacy_component.click_event(),
        Some(&ClickEvent::SuggestCommand("/op".to_owned()))
    );
}

#[test]
fn component_serializes_minestom_hover_event_payload_fields() {
    let entity_uuid = Uuid::parse_str("5ca89bac-bca8-413b-a136-fd8fa88a6ab0").unwrap();
    let hover_events = [
        (
            HoverEvent::ShowText(Box::new(TextComponent::literal("hover"))),
            json!({"action": "show_text", "value": "hover"}),
        ),
        (
            HoverEvent::ShowItem(HoverItem {
                id: "minecraft:stone".to_owned(),
                count: 3,
                components: NbtCompound::new(),
            }),
            json!({"action": "show_item", "id": "minecraft:stone", "count": 3}),
        ),
        (
            HoverEvent::ShowEntity(HoverEntity {
                id: "minecraft:zombie".to_owned(),
                uuid: entity_uuid,
                name: Some(Box::new(TextComponent::literal("Zombie"))),
            }),
            json!({
                "action": "show_entity",
                "id": "minecraft:zombie",
                "uuid": "5ca89bac-bca8-413b-a136-fd8fa88a6ab0",
                "name": "Zombie"
            }),
        ),
    ];

    for (hover_event, expected) in hover_events {
        let component = TextComponent::text("hover")
            .hover_event(hover_event)
            .build();
        let value = serde_json::to_value(component).unwrap();

        assert_eq!(value["hover_event"], expected);
        assert!(value.get("hoverEvent").is_none());
        assert!(value["hover_event"].get("contents").is_none());
    }
}

#[test]
fn component_serializes_hover_item_data_components() {
    let components =
        NbtCompound::new().put("minecraft:custom_name", Nbt::String("Apple".to_owned()));
    let component = TextComponent::text("hover")
        .hover_event(HoverEvent::ShowItem(HoverItem {
            id: "minecraft:apple".to_owned(),
            count: 1,
            components,
        }))
        .build();
    let value = serde_json::to_value(component).unwrap();

    assert_eq!(
        value["hover_event"]["components"]["minecraft:custom_name"],
        json!("Apple")
    );
}

#[test]
fn component_serializes_object_sprite_and_player_head_payload_fields() {
    let sprite_component = TextComponent::object(ObjectContents::Sprite(SpriteObjectContents {
        atlas: Some("minecraft:gui".to_owned()),
        sprite: "minecraft:toast/system".to_owned(),
    }))
    .fallback(TextComponent::literal("sprite fallback"))
    .build();
    let player_head_uuid = Uuid::parse_str("8667ba71-b85a-4004-af54-457a9734eed7").unwrap();
    let player_head_component =
        TextComponent::object(ObjectContents::PlayerHead(PlayerHeadObjectContents {
            name: Some("Steve".to_owned()),
            id: Some(player_head_uuid),
            properties: vec![PlayerHeadProfileProperty {
                name: "textures".to_owned(),
                value: "texture-data".to_owned(),
                signature: Some("signature-data".to_owned()),
            }],
            texture: Some("minecraft:player_head".to_owned()),
            hat: false,
        }))
        .fallback(TextComponent::literal("head fallback"))
        .build();

    let sprite_value = serde_json::to_value(sprite_component).unwrap();
    let player_head_value = serde_json::to_value(player_head_component).unwrap();

    assert_eq!(sprite_value["type"], json!("object"));
    assert_eq!(sprite_value["atlas"], json!("minecraft:gui"));
    assert_eq!(sprite_value["sprite"], json!("minecraft:toast/system"));
    assert_eq!(sprite_value["fallback"], json!("sprite fallback"));
    assert_eq!(player_head_value["type"], json!("object"));
    assert_eq!(player_head_value["player"]["name"], json!("Steve"));
    assert_eq!(player_head_value["player"]["id"], json!(player_head_uuid));
    assert_eq!(
        player_head_value["player"]["properties"][0]["name"],
        json!("textures")
    );
    assert_eq!(
        player_head_value["player"]["body"],
        json!("minecraft:player_head")
    );
    assert!(player_head_value["player"].get("missing").is_none());
    assert_eq!(player_head_value["hat"], json!(false));
}

#[test]
fn component_serializes_player_head_without_null_profile_fields() {
    let player_head_component =
        TextComponent::object(ObjectContents::PlayerHead(PlayerHeadObjectContents {
            name: Some("Steve".to_owned()),
            id: None,
            properties: Vec::new(),
            texture: None,
            hat: true,
        }))
        .build();
    let player_head_value = serde_json::to_value(player_head_component).unwrap();

    assert_eq!(player_head_value["player"]["name"], json!("Steve"));
    assert!(player_head_value["player"].get("id").is_none());
    assert!(player_head_value["player"].get("properties").is_none());
    assert!(player_head_value["player"].get("body").is_none());
    assert!(player_head_value.get("hat").is_none());
}

#[test]
fn minimessage_parses_styles_interactivity_and_object_components() {
    let component = MiniMessage::mini_message()
        .deserialize(
            "<bold><red>Hi</red></bold><click:suggest_command:/test all>click</click><sprite:minecraft:items:minecraft:item/apple>",
        )
        .unwrap();
    let value = serde_json::to_value(component).unwrap();

    assert_eq!(value["extra"][0]["text"], json!("Hi"));
    assert_eq!(value["extra"][0]["color"], json!("red"));
    assert_eq!(value["extra"][0]["bold"], json!(true));
    assert_eq!(
        value["extra"][1]["click_event"]["action"],
        json!("suggest_command")
    );
    assert_eq!(
        value["extra"][1]["click_event"]["command"],
        json!("/test all")
    );
    assert_eq!(value["extra"][2]["type"], json!("object"));
    assert_eq!(value["extra"][2]["atlas"], json!("minecraft:items"));
    assert_eq!(value["extra"][2]["sprite"], json!("minecraft:item/apple"));
}

#[test]
fn minimessage_parses_escaped_open_bracket_before_color_tag() {
    let component = MiniMessage::mini_message()
        .deserialize("<<gold>example</gold>>")
        .unwrap();
    let value = serde_json::to_value(component).unwrap();

    assert_eq!(
        value,
        json!({"extra": [{"color": "gold", "text": "example"}, ">"], "text": "<"})
    );
}

#[test]
fn minimessage_matches_adventure_json_root_shape() {
    let cases = [
        (
            "< <gold>test</gold> >",
            json!({"extra": [{"color": "gold", "text": "test"}, " >"], "text": "< "}),
        ),
        (
            "<gold>test</gold>",
            json!({"color": "gold", "text": "test"}),
        ),
        (
            "plain<gold>test</gold>",
            json!({"extra": [{"color": "gold", "text": "test"}], "text": "plain"}),
        ),
        (
            "<gold>test</gold>plain",
            json!({"extra": [{"color": "gold", "text": "test"}, "plain"], "text": ""}),
        ),
        (
            "a<red>b</red>c",
            json!({"extra": [{"color": "red", "text": "b"}, "c"], "text": "a"}),
        ),
        ("plain", json!("plain")),
        ("", json!("")),
    ];

    for (input, expected) in cases {
        let component = MiniMessage::mini_message().deserialize(input).unwrap();
        let value = serde_json::to_value(component).unwrap();

        assert_eq!(value, expected);
    }
}

#[test]
fn minimessage_parses_gradient_as_colored_text_children() {
    let component = MiniMessage::mini_message()
        .deserialize("<gradient:#ff0000:#00ff00>abc</gradient>")
        .unwrap();
    let value = serde_json::to_value(component).unwrap();

    assert_eq!(value["extra"][0]["text"], json!("a"));
    assert_eq!(value["extra"][0]["color"], json!("#ff0000"));
    assert_eq!(value["extra"][1]["text"], json!("b"));
    assert_eq!(value["extra"][1]["color"], json!("#808000"));
    assert_eq!(value["extra"][2]["text"], json!("c"));
    assert_eq!(value["extra"][2]["color"], json!("#00ff00"));
}

#[test]
fn component_serializes_click_event_to_modern_nbt_shape() {
    let component = TextComponent::text("click")
        .click_event(ClickEvent::SuggestCommand("/op".to_owned()))
        .build();
    let nbt = component.to_nbt_compound();
    let value = spinel_nbt::nbt_to_json(Nbt::Compound(nbt));

    assert_eq!(value["click_event"]["action"], json!("suggest_command"));
    assert_eq!(value["click_event"]["command"], json!("/op"));
    assert!(value.get("clickEvent").is_none());
    assert!(value["click_event"].get("value").is_none());
}

#[test]
fn component_serializes_to_nbt_without_runtime_todos() {
    let component = TextComponent::translatable("chat.type.text")
        .append("fallback")
        .build();
    let nbt = component.to_nbt_compound();

    assert_eq!(
        nbt.get("translate"),
        Some(&Nbt::String("chat.type.text".to_owned()))
    );
    assert!(matches!(nbt.get("extra"), Some(Nbt::List(_))));
}

#[test]
fn component_serializes_plain_text_to_nbt_text_compound() {
    let component = TextComponent::literal("hello");
    let nbt = component.to_nbt_compound();

    assert_eq!(nbt.get("text"), Some(&Nbt::String("hello".to_owned())));
}

#[test]
fn component_serializes_text_children_to_nbt_compound_list() {
    let component = MiniMessage::mini_message()
        .deserialize("< <gold>test</gold> >")
        .unwrap();
    let nbt = component.to_nbt_compound();

    assert!(
        matches!(nbt.get("extra"), Some(Nbt::List(children)) if children.iter().all(|child| matches!(child, Nbt::Compound(_))))
    );
}

#[test]
fn component_writes_named_color_to_ansi() {
    let component =
        TextComponent::literal_with_color("joined", TextColor::from_named(NamedTextColor::Yellow));

    assert_eq!(component.to_ansi(), "\x1b[38;2;255;255;85mjoined\x1b[0m");
}

#[test]
fn component_writes_hex_color_to_ansi() {
    let component = TextComponent::literal_with_color("custom", TextColor::from_hex("#12abEF"));

    assert_eq!(component.to_ansi(), "\x1b[38;2;18;171;239mcustom\x1b[0m");
}

#[test]
fn component_writes_plain_text_to_ansi_without_reset() {
    let component = TextComponent::literal("plain");

    assert_eq!(component.to_ansi(), "plain");
}

#[test]
fn component_resets_ansi_before_unstyled_sibling() {
    let component = TextComponent::text("")
        .append(TextComponent::literal_with_color(
            "styled",
            TextColor::from_named(NamedTextColor::Red),
        ))
        .append("plain")
        .build();

    assert_eq!(
        component.to_ansi(),
        "\x1b[38;2;255;85;85mstyled\x1b[0mplain"
    );
}
