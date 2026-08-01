use crate::network::client::instance::Client;
use crate::network::configuration::duplicate_profile::{
    client_has_duplicate_profile, kick_duplicate_profile,
};
use crate::server::MinecraftServer;
use spinel_core::network::serverbound::configuration::finish_configuration::FinishConfigurationPacket;
use spinel_macros::fn_packet_listener;
use spinel_network::ConnectionState;
use std::io;

#[fn_packet_listener(id: "finish_configuration", state: ConnectionState::Configuration)]
pub(super) fn on_finish_configuration(
    client: &mut Client,
    _packet: FinishConfigurationPacket,
    server: &mut MinecraftServer,
) -> bool {
    if client_has_duplicate_profile(client, server) {
        kick_duplicate_profile(client, server);
        return true;
    }

    client.state = ConnectionState::Play;
    dispatch_play_packets(client, server).is_ok()
}

fn dispatch_play_packets(client: &mut Client, server: &mut MinecraftServer) -> io::Result<()> {
    server.enter_player_world(client)
}
