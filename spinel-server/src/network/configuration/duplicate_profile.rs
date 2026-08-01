use crate::network::client::instance::Client;
use crate::server::MinecraftServer;
use spinel_utils::component::text::TextComponent;

const DUPLICATE_LOGIN_TRANSLATION_KEY: &str = "multiplayer.disconnect.duplicate_login";

pub(super) fn client_has_duplicate_profile(client: &Client, server: &MinecraftServer) -> bool {
    let Some(login_metadata) = client.login_metadata.as_ref() else {
        return false;
    };
    let Some(game_profile) = login_metadata.game_profile.as_ref() else {
        return false;
    };

    server
        .world_manager
        .online_player_by_uuid_from_another_connection(game_profile.uuid, client.addr)
        .is_some()
}

pub(super) fn kick_duplicate_profile(client: &mut Client, server: &mut MinecraftServer) {
    let _ = server.kick(client, duplicate_login_disconnect_message());
}

fn duplicate_login_disconnect_message() -> TextComponent {
    TextComponent::translatable(DUPLICATE_LOGIN_TRANSLATION_KEY).build()
}
