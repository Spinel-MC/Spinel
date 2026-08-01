use crate::entity::{Entity, Player};
use crate::network::client::instance::Client;
use crate::network::client::metadata::LoginMetadata;
use crate::network::configuration::finish_configuration::on_finish_configuration;
use crate::network::configuration::known_packs::create_player;
use crate::server::MinecraftServer;
use spinel_core::network::clientbound::configuration::disconnect::ConfigurationDisconnectPacket;
use spinel_core::network::serverbound::configuration::finish_configuration::FinishConfigurationPacket;
use spinel_network::types::game_profile::{GameProfile, GameProfileProperty};
use spinel_network::{ConnectionState, DataType, PacketDecoder, VarIntWrapper};
use spinel_registry::dimension_type::DimensionType;
use spinel_utils::component::variant::ComponentType;
use std::io::Cursor;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use uuid::Uuid;

#[test]
fn create_player_applies_authenticated_profile_texture_property() {
    let (mut client, _peer_stream) = connected_client();
    let mut login_metadata = LoginMetadata::new(0);
    login_metadata.game_profile = Some(GameProfile {
        uuid: Uuid::from_u128(0x11111111_2222_3333_4444_555555555555),
        username: "Player".to_string(),
        properties: vec![GameProfileProperty {
            name: "textures".to_string(),
            value: "texture-data".to_string(),
            signature: Some("texture-signature".to_string()),
        }],
    });
    client.login_metadata = Some(login_metadata);
    let mut server = MinecraftServer::new();

    let player = create_player(&mut client, &mut server).unwrap();

    let player_info_packet = player.get_player_info_packet();
    let properties = &player_info_packet.entries.0[0].properties;
    assert_eq!(properties.len(), 1);
    assert_eq!(properties[0].name, "textures");
    assert_eq!(properties[0].value, "texture-data");
    assert_eq!(
        properties[0].signature.as_deref(),
        Some("texture-signature")
    );
}

#[test]
fn finish_configuration_rejects_duplicate_profile_from_another_connection() {
    let duplicate_uuid = Uuid::from_u128(0x11111111_2222_3333_4444_555555555555);
    let (mut client, mut peer_stream) = connected_client();
    let mut login_metadata = LoginMetadata::new(0);
    login_metadata.game_profile = Some(GameProfile {
        uuid: duplicate_uuid,
        username: "Incoming".to_string(),
        properties: Vec::new(),
    });
    client.state = ConnectionState::Configuration;
    client.login_metadata = Some(login_metadata);
    let mut server = MinecraftServer::new();
    add_online_player(&mut server, duplicate_uuid);

    assert!(on_finish_configuration(
        &mut client,
        FinishConfigurationPacket,
        &mut server
    ));

    let packet_frame = PacketDecoder::new().read_frame(&mut peer_stream).unwrap();
    let mut packet_cursor = Cursor::new(packet_frame);
    let packet_id = VarIntWrapper::decode(&mut packet_cursor).unwrap().0;
    let disconnect_packet = ConfigurationDisconnectPacket::decode(&mut packet_cursor).unwrap();
    assert_eq!(packet_id, ConfigurationDisconnectPacket::get_id());
    assert_eq!(
        disconnect_packet.reason.content,
        ComponentType::Translatable {
            key: "multiplayer.disconnect.duplicate_login".to_string(),
            fallback: None,
            args: Vec::new(),
        }
    );
    assert_eq!(client.state, ConnectionState::Configuration);
}

fn connected_client() -> (Client, TcpStream) {
    let listener = TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)).unwrap();
    let server_address = listener.local_addr().unwrap();
    let client_stream = TcpStream::connect(server_address).unwrap();
    let (peer_stream, client_address) = listener.accept().unwrap();
    let client = Client::new(
        client_stream,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), client_address.port()),
    );
    (client, peer_stream)
}

fn add_online_player(server: &mut MinecraftServer, player_uuid: Uuid) -> (Client, TcpStream) {
    let (mut client, peer_stream) = connected_client();
    client.state = ConnectionState::Play;
    let world_uuid = server.world_manager.create_world(DimensionType::OVERWORLD);
    let mut player = Player::new(player_uuid, "Existing".to_string(), 0, client.addr);
    player.set_client(&mut client);
    player.mark_entered_world();
    server
        .world_manager
        .add_entity(world_uuid, Entity::Player(player));
    (client, peer_stream)
}
