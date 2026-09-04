use crate::entity::{Entity, EntityPosition, Player, PlayerHand, PlayerSpawnPoint};
use crate::network::client::instance::Client;
use crate::server::MinecraftServer;
use crate::world::{
    Block, BlockHandler, BlockHandlerDestroy, BlockHandlerPlacement, BlockHandlerTick,
    BlockInstance, BlockLookupCondition, BlockPlacementRule, BlockPlacementState, BlockPosition,
    BlockReplacement, BlockUpdateState, BossBar, Chunk, ChunkLoader, ChunkPosition, Explosion,
    Weather, World, WorldBorder, WorldBossBarColor, WorldBossBarOverlay, WorldManager,
    WorldSoundEmitter,
};
use spinel_core::network::clientbound::play::block_entity_data::BlockEntityDataPacket;
use spinel_core::network::clientbound::play::block_update::BlockUpdatePacket;
use spinel_core::network::clientbound::play::boss_bar::BossBarPacket;
use spinel_core::network::clientbound::play::entity_sound_effect::EntitySoundEffectPacket;
use spinel_core::network::clientbound::play::entity_status::EntityStatusPacket;
use spinel_core::network::clientbound::play::explosion::ExplosionPacket;
use spinel_core::network::clientbound::play::game_event::GameEventPacket;
use spinel_core::network::clientbound::play::initialize_world_border::InitializeWorldBorderPacket;
use spinel_core::network::clientbound::play::login_play::LoginPlayPacket;
use spinel_core::network::clientbound::play::player_info_remove::PlayerInfoRemovePacket;
use spinel_core::network::clientbound::play::player_info_update::PlayerInfoUpdatePacket;
use spinel_core::network::clientbound::play::remove_entities::RemoveEntitiesPacket;
use spinel_core::network::clientbound::play::respawn::RespawnPacket;
use spinel_core::network::clientbound::play::set_chunk_cache_center::SetChunkCacheCenterPacket;
use spinel_core::network::clientbound::play::set_default_spawn_position::SetDefaultSpawnPositionPacket;
use spinel_core::network::clientbound::play::set_entity_data::SetEntityDataPacket;
use spinel_core::network::clientbound::play::set_player_inventory::SetPlayerInventoryPacket;
use spinel_core::network::clientbound::play::set_time::SetTimePacket;
use spinel_core::network::clientbound::play::sound_effect::SoundEffectPacket;
use spinel_core::network::clientbound::play::sync_player_pos::SyncPlayerPositionPacket;
use spinel_core::network::clientbound::play::world_event::WorldEventPacket;
use spinel_nbt::{Nbt, NbtCompound, Tag, TagReadable, TagWritable};
use spinel_network::types::Identifier;
use spinel_network::types::sound::SoundEvent;
use spinel_network::{ConnectionState, DataType};
use spinel_registry::block_entity_type::BlockEntityType;
use spinel_registry::data_components::vanilla_components::CONSUMABLE;
use spinel_registry::{
    Biome, Consumable, EntityType, ItemAnimation, ItemStack, Material, Registries,
};
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use uuid::Uuid;

#[test]
fn world_and_chunk_tags_match_reference_tag_handler_surface() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let mut chunk = Chunk::new(ChunkPosition::new(0, 0));
    let world_score = Tag::<i32>::integer("world_score");
    let chunk_score = Tag::<i32>::integer("chunk_score");

    world.set_tag(&world_score, Some(7));
    chunk.set_tag(&chunk_score, Some(9));

    assert_eq!(world.get_tag(&world_score), Some(7));
    assert_eq!(chunk.get_tag(&chunk_score), Some(9));
    world.remove_tag(&world_score);
    chunk.remove_tag(&chunk_score);
    assert_eq!(world.get_tag(&world_score), None);
    assert_eq!(chunk.get_tag(&chunk_score), None);
}

#[test]
fn world_scheduler_runs_next_tick_before_time_and_tick_end_after_world_work() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );

    world.schedule_next_tick(|world| {
        world.set_world_age(40);
    });
    world.schedule_tick_end(|world| {
        world.set_time(200);
    });
    world.tick();

    assert_eq!(world.world_age(), 41);
    assert_eq!(world.time(), 200);
    assert_eq!(world.scheduler().next_tick_callback_count(), 0);
    assert_eq!(world.scheduler().tick_end_callback_count(), 0);
}

#[test]
fn completed_item_use_sends_finish_status_then_hand_slot_then_active_hand_stop_metadata() {
    let mut server = MinecraftServer::new();
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let mut client = test_client();
    client.state = ConnectionState::Play;
    client.server_ptr = Some(&mut server as *mut MinecraftServer as usize);
    client.enable_outbound_packet_queue();
    let mut player = Player::new(Uuid::new_v4(), "Consumer".to_string(), 0, client.addr);
    let item_stack = ItemStack::of(Material::APPLE).with(
        CONSUMABLE,
        Consumable::new(
            0.1,
            ItemAnimation::Eat,
            Identifier::minecraft("entity.generic.eat"),
            true,
            Vec::new(),
        ),
    );
    player.set_client(&mut client);
    player.mark_entered_world();
    player.set_item_in_hand(PlayerHand::Main, item_stack);
    player
        .use_item(PlayerHand::Main, 0, &mut server, &mut client)
        .unwrap();
    world.add_entity(Entity::Player(player));
    world.tick();
    client.discard_queued_outbound_packets();

    world.tick();

    let packet_ids = client.queued_outbound_packet_ids();
    let packet_payloads = client.queued_outbound_packet_payloads();
    let hand_slot_packet = packet_payloads
        .iter()
        .find_map(|(packet_id, payload)| {
            (*packet_id == SetPlayerInventoryPacket::get_id())
                .then(|| SetPlayerInventoryPacket::decode(&mut payload.as_slice()).unwrap())
        })
        .unwrap();
    let active_hand_metadata_packet = packet_payloads
        .iter()
        .find_map(|(packet_id, payload)| {
            (*packet_id == SetEntityDataPacket::get_id())
                .then(|| SetEntityDataPacket::decode(&mut payload.as_slice()).unwrap())
        })
        .unwrap();
    assert_packet_order(
        &packet_ids,
        &[
            EntityStatusPacket::get_id(),
            SetPlayerInventoryPacket::get_id(),
            SetEntityDataPacket::get_id(),
        ],
    );
    assert_eq!(hand_slot_packet.slot, 0);
    assert!(
        active_hand_metadata_packet
            .entries
            .0
            .iter()
            .any(|entry| entry.index == 8)
    );
}

#[test]
fn world_event_node_dispatches_world_scoped_callbacks() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let event_count = Arc::new(AtomicUsize::new(0));
    let listener_count = event_count.clone();

    world.event_node().listen("WorldTickEvent", move |_| {
        listener_count.fetch_add(1, Ordering::SeqCst);
    });
    world.tick();

    assert_eq!(event_count.load(Ordering::SeqCst), 1);
    assert_eq!(world.event_node().listener_count("WorldTickEvent"), 1);
}

#[test]
fn section_invalidation_marks_light_and_clears_chunk_packet_cache() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let registries = Registries::new_vanilla();
    let chunk_position = ChunkPosition::new(0, 0);

    world.load_chunk(chunk_position).unwrap();
    let chunk = world.chunk(chunk_position).unwrap();
    let cached_chunk_data = chunk.data(&registries).unwrap();

    assert!(!chunk.is_invalidated());
    assert!(world.invalidate_section(0, 0, 0));

    let chunk = world.chunk(chunk_position).unwrap();
    let section = chunk.section(0).unwrap();

    assert!(chunk.is_invalidated());
    assert!(section.sky_light_is_invalidated());
    assert!(section.block_light_is_invalidated());
    assert_ne!(
        cached_chunk_data.sections.as_ptr(),
        chunk.data(&registries).unwrap().sections.as_ptr()
    );
}

#[test]
fn world_light_reads_match_loaded_chunk_and_missing_chunk_edges() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );

    assert_eq!(world.block_light(BlockPosition::new(0, 64, 0)), 0);
    assert_eq!(world.sky_light(BlockPosition::new(0, 64, 0)), 0);

    world.load_chunk(ChunkPosition::new(-1, -1)).unwrap();

    assert_eq!(world.block_light(BlockPosition::new(-1, 64, -1)), 0);
    assert_eq!(world.sky_light(BlockPosition::new(-1, 64, -1)), 15);
}

#[test]
fn world_entity_line_of_sight_matches_reference_entity_raycast_surface() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let mut source = Entity::new(EntityType::ZOMBIE);
    let mut target = Entity::new(EntityType::ZOMBIE);
    let source_id = source.get_entity_id();
    let target_id = target.get_entity_id();

    source.set_position(EntityPosition::new(0.5, 64.0, 0.5, 0.0, 0.0));
    target.set_position(EntityPosition::new(0.5, 64.0, 5.5, 0.0, 0.0));
    world.load_chunk(ChunkPosition::new(0, 0)).unwrap();
    world.add_entity(source);
    world.add_entity(target);

    assert_eq!(
        world.line_of_sight(source_id, 8),
        Vec::<BlockPosition>::new()
    );
    assert!(world.has_line_of_sight(source_id, target_id));
    assert!(world.has_exact_line_of_sight(source_id, target_id, true));
    assert_eq!(
        world
            .line_of_sight_entity(source_id, 8.0, |entity| entity.get_entity_id() == target_id)
            .map(Entity::get_entity_id),
        Some(target_id)
    );

    let blocking_position = BlockPosition::new(0, 65, 3);
    world.set_block(blocking_position, Block::STONE).unwrap();

    assert_eq!(
        world.target_block_position(source_id, 8),
        Some(blocking_position)
    );
    assert_eq!(world.line_of_sight(source_id, 8), vec![blocking_position]);
    assert!(!world.has_line_of_sight(source_id, target_id));
    assert!(
        world
            .line_of_sight_entity(source_id, 8.0, |entity| entity.get_entity_id() == target_id)
            .is_none()
    );
}

#[test]
fn invalidated_light_relights_before_reading_levels() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let lit_position = BlockPosition::new(0, 64, 0);
    let solid_position = BlockPosition::new(1, 64, 0);
    let chunk_position = ChunkPosition::new(0, 0);

    world.load_chunk(chunk_position).unwrap();
    world.set_block(lit_position, Block::GLOWSTONE).unwrap();
    world.set_block(solid_position, Block::STONE).unwrap();

    assert_eq!(world.block_light(lit_position), 15);
    assert_eq!(world.sky_light(solid_position), 0);

    let chunk = world.chunk(chunk_position).unwrap();
    let section = chunk.section_at_block_y(64).unwrap();

    assert!(!section.block_light_is_invalidated());
    assert!(!section.sky_light_is_invalidated());
    assert!(chunk.is_invalidated());
}

#[test]
fn block_action_requires_loaded_chunk_and_targets_chunk_viewers() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let position = BlockPosition::new(0, 64, 0);

    assert!(world.send_block_action(position, 1, 2).is_err());

    world.load_chunk(ChunkPosition::new(0, 0)).unwrap();

    assert!(world.send_block_action(position, 1, 2).is_ok());
}

#[test]
fn world_weather_api_updates_weather_state() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );

    assert_eq!(world.weather(), Weather::CLEAR);
    world.set_weather(Weather::new(0.75, 0.25).unwrap());

    assert_eq!(world.weather().rain_level(), 0.75);
    assert_eq!(world.weather().thunder_level(), 0.25);
}

#[test]
fn weather_validates_levels_and_matches_reference_immutable_updates() {
    assert!(Weather::new(-0.01, 0.0).is_err());
    assert!(Weather::new(0.0, 1.01).is_err());
    assert!(Weather::new(f32::NAN, 0.0).is_err());
    assert_eq!(
        Weather::CLEAR.with_rain_level(0.5).unwrap(),
        Weather::new(0.5, 0.0).unwrap()
    );
    assert_eq!(
        Weather::RAIN.with_thunder_level(0.75).unwrap(),
        Weather::new(1.0, 0.75).unwrap()
    );
    assert_eq!(
        Weather::THUNDER
            .map_rain_level(|rain_level| rain_level * 0.5)
            .unwrap(),
        Weather::new(0.5, 1.0).unwrap()
    );
    assert_eq!(
        Weather::THUNDER
            .map_thunder_level(|thunder_level| thunder_level * 0.5)
            .unwrap(),
        Weather::new(0.5, 1.0).unwrap()
    );
}

#[test]
fn world_weather_transition_ticks_follow_reference_overload() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );

    assert!(
        world
            .set_weather_with_transition(Weather::new(1.0, 0.0).unwrap(), 0)
            .is_err()
    );
    world
        .set_weather_with_transition(Weather::new(1.0, 0.5).unwrap(), 4)
        .unwrap();
    world.tick();

    assert_eq!(world.weather().rain_level(), 1.0);
    assert_eq!(world.remaining_rain_transition_ticks(), 3);
    assert_eq!(world.remaining_thunder_transition_ticks(), 3);
    assert_eq!(world.transitioning_weather().rain_level(), 0.25);
    assert_eq!(world.transitioning_weather().thunder_level(), 0.125);
}

#[test]
fn world_set_biome_loads_chunk_updates_palette_and_timestamp() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let position = BlockPosition::new(-1, 64, -1);
    let chunk_position = ChunkPosition::new(-1, -1);
    let previous_change_time = world.last_block_change_time();

    assert!(world.chunk(chunk_position).is_none());
    assert!(world.set_biome(position, Biome::BADLANDS).unwrap());

    assert_eq!(world.biome_at(position).unwrap(), Biome::BADLANDS);
    assert!(world.chunk(chunk_position).unwrap().is_invalidated());
    assert!(world.last_block_change_time() >= previous_change_time);
}

#[test]
fn world_block_lookup_conditions_match_reference_cached_and_none_edges() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let position = BlockPosition::new(1, 64, 1);
    let chunk_position = ChunkPosition::new(0, 0);

    assert_eq!(
        world
            .block_at_with_condition(position, BlockLookupCondition::Cached)
            .unwrap(),
        None
    );
    assert!(world.chunk(chunk_position).is_none());
    assert_eq!(
        world
            .block_at_with_condition(position, BlockLookupCondition::None)
            .unwrap(),
        Some(Block::AIR)
    );
    assert!(world.chunk(chunk_position).is_some());
    world.set_block(position, Block::STONE).unwrap();
    assert_eq!(
        world
            .block_at_with_condition(position, BlockLookupCondition::Type)
            .unwrap(),
        Some(Block::STONE)
    );
}

#[test]
fn world_chunk_loader_getter_exposes_assigned_loader_without_mutable_ownership() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );

    world.set_chunk_loader(CountingUnloadLoader {
        unload_count: Arc::new(AtomicUsize::new(0)),
    });

    assert!(!world.chunk_loader().supports_parallel_loading());
    assert!(!world.chunk_loader().supports_parallel_saving());
}

#[test]
fn world_border_api_matches_reference_initialize_packet_surface() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let border = WorldBorder::new(128.0, 4.0, -8.0, 6, 20, 256).unwrap();
    let mut client = test_client();
    client.state = ConnectionState::Play;
    client.enable_outbound_packet_queue();
    let mut player = Player::new(
        Uuid::nil(),
        "BorderViewer".to_string(),
        0,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25565),
    );
    player.set_client(&mut client);
    player.mark_entered_world();
    world.add_entity(Entity::Player(player));

    world.set_world_border(border);

    let packet = world.create_initialize_world_border_packet();
    assert_eq!(world.get_world_border(), border);
    assert_eq!(packet.center_x, 4.0);
    assert_eq!(packet.center_z, -8.0);
    assert_eq!(packet.old_diameter, 128.0);
    assert_eq!(packet.new_diameter, 128.0);
    assert_eq!(packet.absolute_max_size, 256);
    assert_eq!(packet.warning_blocks, 6);
    assert_eq!(packet.warning_time, 20);
    assert_eq!(
        client.queued_outbound_packet_ids(),
        vec![InitializeWorldBorderPacket::get_id()]
    );
}

#[test]
fn world_play_sound_except_sends_positioned_sound_to_all_but_excluded_player() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let excluded_uuid = Uuid::new_v4();
    let included_uuid = Uuid::new_v4();
    let mut excluded_client = test_client();
    let mut included_client = test_client();
    excluded_client.state = ConnectionState::Play;
    included_client.state = ConnectionState::Play;
    excluded_client.enable_outbound_packet_queue();
    included_client.enable_outbound_packet_queue();
    let mut excluded_player = Player::new(
        excluded_uuid,
        "Excluded".to_string(),
        0,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25565),
    );
    let mut included_player = Player::new(
        included_uuid,
        "Included".to_string(),
        1,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25566),
    );
    excluded_player.set_client(&mut excluded_client);
    included_player.set_client(&mut included_client);
    excluded_player.mark_entered_world();
    included_player.mark_entered_world();
    world.add_entity(Entity::Player(excluded_player));
    world.add_entity(Entity::Player(included_player));
    excluded_client.discard_queued_outbound_packets();
    included_client.discard_queued_outbound_packets();

    world
        .play_sound_except(
            Some(excluded_uuid),
            SoundEvent::Id(2),
            1,
            EntityPosition::new(1.25, 65.0, -3.5, 0.0, 0.0),
            0.75,
            1.25,
            42,
        )
        .unwrap();

    assert!(excluded_client.queued_outbound_packet_ids().is_empty());
    assert_eq!(
        included_client.queued_outbound_packet_ids(),
        vec![SoundEffectPacket::get_id()]
    );
}

#[test]
fn world_play_sound_generates_a_seeded_positioned_sound_packet() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let mut client = test_client();
    client.state = ConnectionState::Play;
    client.enable_outbound_packet_queue();
    let mut player = Player::new(
        Uuid::new_v4(),
        "Viewer".to_string(),
        0,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25565),
    );
    player.set_client(&mut client);
    player.mark_entered_world();
    world.add_entity(Entity::Player(player));
    world.set_sound_random_seed(42);

    world
        .play_sound(
            SoundEvent::Id(2),
            7,
            EntityPosition::new(1.25, 65.0, -3.5, 0.0, 0.0),
            0.75,
            1.25,
        )
        .unwrap();

    let (_, payload) = client
        .queued_outbound_packet_payloads()
        .into_iter()
        .next()
        .unwrap();
    let packet = SoundEffectPacket::decode(&mut payload.as_slice()).unwrap();
    assert_eq!(packet.source_id, 7);
    assert_eq!(packet.position.x, 1.25);
    assert_eq!(packet.position.y, 65.0);
    assert_eq!(packet.position.z, -3.5);
    assert_eq!(packet.volume, 0.75);
    assert_eq!(packet.pitch, 1.25);
    assert_ne!(packet.seed, 0);
}

#[test]
fn world_play_sound_except_emitter_delegates_self_emitter_per_player() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let excluded_uuid = Uuid::new_v4();
    let included_uuid = Uuid::new_v4();
    let mut excluded_client = test_client();
    let mut included_client = test_client();
    excluded_client.state = ConnectionState::Play;
    included_client.state = ConnectionState::Play;
    excluded_client.enable_outbound_packet_queue();
    included_client.enable_outbound_packet_queue();
    let mut excluded_player = Player::new(
        excluded_uuid,
        "Excluded".to_string(),
        0,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25565),
    );
    let mut included_player = Player::new(
        included_uuid,
        "Included".to_string(),
        1,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25566),
    );
    excluded_player.set_client(&mut excluded_client);
    included_player.set_client(&mut included_client);
    excluded_player.mark_entered_world();
    included_player.mark_entered_world();
    world.add_entity(Entity::Player(excluded_player));
    world.add_entity(Entity::Player(included_player));
    excluded_client.discard_queued_outbound_packets();
    included_client.discard_queued_outbound_packets();

    world
        .play_sound_except_emitter(
            Some(excluded_uuid),
            SoundEvent::Id(2),
            1,
            WorldSoundEmitter::SelfPlayer,
            0.75,
            1.25,
            42,
        )
        .unwrap();

    assert!(excluded_client.queued_outbound_packet_ids().is_empty());
    assert_eq!(
        included_client.queued_outbound_packet_ids(),
        vec![EntitySoundEffectPacket::get_id()]
    );
}

#[test]
fn world_boss_bar_api_tracks_unique_bars_and_dispatches_show_hide_packets() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let mut client = test_client();
    client.state = ConnectionState::Play;
    client.enable_outbound_packet_queue();
    let mut player = Player::new(
        Uuid::nil(),
        "BossViewer".to_string(),
        0,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25565),
    );
    player.set_client(&mut client);
    player.mark_entered_world();
    world.add_entity(Entity::Player(player));
    let boss_bar = BossBar::new(
        spinel_utils::component::text::TextComponent::literal("Boss"),
        0.5,
        WorldBossBarColor::Purple,
        WorldBossBarOverlay::Notched10,
        0,
    );
    let boss_bar_id = boss_bar.id();

    assert!(world.show_boss_bar(boss_bar.clone()).unwrap());
    assert!(!world.show_boss_bar(boss_bar).unwrap());
    assert_eq!(world.boss_bars().len(), 1);
    assert!(world.hide_boss_bar(boss_bar_id).unwrap());
    assert!(!world.hide_boss_bar(boss_bar_id).unwrap());
    assert!(world.boss_bars().is_empty());
    assert_eq!(
        client.queued_outbound_packet_ids(),
        vec![BossBarPacket::get_id(), BossBarPacket::get_id()]
    );
}

#[test]
fn world_explosion_supplier_get_set_and_clear_match_reference_surface() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let center = EntityPosition::new(1.0, 2.0, 3.0, 0.0, 0.0);

    assert!(world.explosion_supplier().is_none());
    world.set_explosion_supplier(|center, strength| {
        Explosion::new(center, strength, vec![BlockPosition::new(1, 2, 3)])
    });

    let explosion = world
        .explosion_supplier()
        .unwrap()
        .create_explosion(center, 4.0);

    assert_eq!(explosion.center(), center);
    assert_eq!(explosion.strength(), 4.0);
    assert_eq!(explosion.affected_blocks(), &[BlockPosition::new(1, 2, 3)]);
    world.clear_explosion_supplier();
    assert!(world.explosion_supplier().is_none());
}

#[test]
fn world_explode_requires_supplier_like_reference_state_branch() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let error = world
        .explode(EntityPosition::new(1.0, 2.0, 3.0, 0.0, 0.0), 4.0)
        .unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
}

#[test]
fn world_explosion_supplier_receives_additional_data() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let observed_data = Arc::new(AtomicBool::new(false));
    let supplier = DataAwareExplosionSupplier {
        observed_data: observed_data.clone(),
    };
    let mut additional_data = NbtCompound::new();
    additional_data.insert("custom".to_string(), Nbt::Int(7));

    world.set_explosion_supplier(supplier);
    world
        .explode_with_data(
            EntityPosition::new(0.0, 64.0, 0.0, 0.0, 0.0),
            2.0,
            Some(&additional_data),
        )
        .unwrap();

    assert!(observed_data.load(Ordering::SeqCst));
}

#[test]
fn world_explode_prepares_removes_blocks_sends_packet_and_runs_hooks() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let chunk_position = ChunkPosition::new(0, 0);
    let block_position = BlockPosition::new(1, 64, 1);
    let post_explosion_count = Arc::new(AtomicUsize::new(0));
    let post_send_count = Arc::new(AtomicUsize::new(0));
    let mut client = test_client();
    client.state = ConnectionState::Play;
    client.enable_outbound_packet_queue();
    let mut player = Player::new(
        Uuid::nil(),
        "ExplosionViewer".to_string(),
        0,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25565),
    );
    player.set_client(&mut client);
    player.mark_entered_world();
    world.add_entity(Entity::Player(player));
    world.load_chunk(chunk_position).unwrap();
    world.set_block(block_position, Block::STONE).unwrap();

    let post_explosion_count_for_hook = post_explosion_count.clone();
    let post_send_count_for_hook = post_send_count.clone();
    world.set_explosion_supplier(move |center, strength| {
        Explosion::new(center, strength, Vec::new())
            .with_prepare(move |_world, _affected_blocks| vec![block_position])
            .with_post_explosion({
                let post_explosion_count = post_explosion_count_for_hook.clone();
                move |_world, affected_blocks, packet| {
                    assert_eq!(affected_blocks, &[block_position]);
                    packet.radius = 3.0;
                    post_explosion_count.fetch_add(1, Ordering::SeqCst);
                }
            })
            .with_post_send({
                let post_send_count = post_send_count_for_hook.clone();
                move |world, affected_blocks| {
                    assert_eq!(affected_blocks, &[block_position]);
                    world.set_block(block_position, Block::DIRT).unwrap();
                    post_send_count.fetch_add(1, Ordering::SeqCst);
                }
            })
    });

    let affected_blocks = world
        .explode(EntityPosition::new(0.0, 64.0, 0.0, 0.0, 0.0), 4.0)
        .unwrap();

    assert_eq!(affected_blocks, vec![block_position]);
    assert_eq!(world.loaded_block_at(block_position), Some(Block::DIRT));
    assert_eq!(post_explosion_count.load(Ordering::SeqCst), 1);
    assert_eq!(post_send_count.load(Ordering::SeqCst), 1);
    assert!(
        client
            .queued_outbound_packet_ids()
            .contains(&ExplosionPacket::get_id())
    );
}

#[test]
fn block_handler_place_destroy_and_chunk_tick_follow_reference_owner_flow() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let handler_counts = Arc::new(BlockHandlerCounts::default());
    let block_position = BlockPosition::new(1, 64, 1);
    let player = Player::new(
        Uuid::nil(),
        "Breaker".to_string(),
        0,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25565),
    );
    let player_id = player.get_entity_id();
    world.add_entity(Entity::Player(player));
    world.load_chunk(ChunkPosition::new(0, 0)).unwrap();

    world.register_block_handler(
        Block::CHEST,
        CountingBlockHandler {
            key: Identifier::minecraft("chest"),
            counts: handler_counts.clone(),
            tickable: true,
        },
    );
    world
        .place_block(BlockHandlerPlacement::new(
            Block::CHEST,
            Block::AIR,
            world.uuid(),
            block_position,
        ))
        .then_some(())
        .unwrap();

    assert_eq!(handler_counts.place_count.load(Ordering::SeqCst), 1);
    assert_eq!(
        world
            .chunk(ChunkPosition::new(0, 0))
            .unwrap()
            .tickable_block_count(),
        1
    );
    assert_eq!(world.tick_chunks(1), 1);
    assert_eq!(handler_counts.tick_count.load(Ordering::SeqCst), 1);
    world.tick();
    assert_eq!(handler_counts.tick_count.load(Ordering::SeqCst), 2);

    assert!(world.break_block(
        player_id,
        block_position,
        crate::events::player_block_interact::BlockFace::Top,
    ));

    assert_eq!(handler_counts.destroy_count.load(Ordering::SeqCst), 1);
    assert_eq!(
        world
            .chunk(ChunkPosition::new(0, 0))
            .unwrap()
            .tickable_block_count(),
        0
    );
}

#[test]
fn block_handler_interaction_routes_through_world_owner_before_item_use() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let handler_counts = Arc::new(BlockHandlerCounts::default());
    let block_position = BlockPosition::new(1, 64, 1);
    let player = Player::new(
        Uuid::nil(),
        "Interactor".to_string(),
        0,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25565),
    );
    let player_id = player.get_entity_id();
    world.add_entity(Entity::Player(player));
    world.load_chunk(ChunkPosition::new(0, 0)).unwrap();
    world.register_block_handler(
        Block::CHEST,
        CountingBlockHandler {
            key: Identifier::minecraft("chest"),
            counts: handler_counts.clone(),
            tickable: false,
        },
    );
    world.set_block(block_position, Block::CHEST).unwrap();

    let handler_allows_item_use = world.interact_block_handler(
        player_id,
        crate::entity::PlayerHand::Main,
        crate::events::player_block_interact::BlockFace::Top,
        block_position,
        (0.5, 1.0, 0.5),
    );

    assert!(!handler_allows_item_use);
    assert_eq!(handler_counts.interact_count.load(Ordering::SeqCst), 1);
}

#[test]
fn block_handler_touch_routes_from_world_entity_tick() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let handler_counts = Arc::new(BlockHandlerCounts::default());
    let block_position = BlockPosition::new(1, 64, 1);
    let mut entity = Entity::new(EntityType::ZOMBIE);
    entity.set_position(EntityPosition::new(1.5, 64.0, 1.5, 0.0, 0.0));
    world.load_chunk(ChunkPosition::new(0, 0)).unwrap();
    world.register_block_handler(
        Block::CHEST,
        CountingBlockHandler {
            key: Identifier::minecraft("chest"),
            counts: handler_counts.clone(),
            tickable: false,
        },
    );
    world.set_block(block_position, Block::CHEST).unwrap();
    world.add_entity(entity);

    world.tick();

    assert_eq!(handler_counts.touch_count.load(Ordering::SeqCst), 1);
}

#[test]
fn block_handler_place_block_requires_loaded_chunk_like_reference() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let block_position = BlockPosition::new(1, 64, 1);

    assert!(!world.place_block(BlockHandlerPlacement::new(
        Block::CHEST,
        Block::AIR,
        world.uuid(),
        block_position,
    )));
}

#[test]
fn block_placement_rule_changes_placed_block_only_when_updates_are_enabled() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let block_position = BlockPosition::new(1, 64, 1);
    world.load_chunk(ChunkPosition::new(0, 0)).unwrap();
    world.register_block_placement_rule(ReplaceOnPlaceRule {
        source_block: Block::STONE,
        placed_block: Block::DIRT,
    });

    assert!(world.place_block_with_updates(
        BlockHandlerPlacement::new(Block::STONE, Block::AIR, world.uuid(), block_position),
        true,
    ));
    assert_eq!(world.loaded_block_at(block_position), Some(Block::DIRT));

    assert!(world.place_block_with_updates(
        BlockHandlerPlacement::new(
            Block::STONE,
            Block::DIRT,
            world.uuid(),
            BlockPosition::new(2, 64, 1),
        ),
        false,
    ));
    assert_eq!(
        world.loaded_block_at(BlockPosition::new(2, 64, 1)),
        Some(Block::STONE)
    );
}

#[test]
fn block_handler_placement_preserves_non_default_block_state() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let block_position = BlockPosition::new(1, 64, 1);
    let block_state = Block::OAK_LOG
        .default_state()
        .with_property("axis", "x")
        .unwrap();
    world.load_chunk(ChunkPosition::new(0, 0)).unwrap();

    assert!(world.place_block_with_updates(
        BlockHandlerPlacement::new(block_state, Block::AIR, world.uuid(), block_position),
        true,
    ));
    assert_eq!(
        world.loaded_block_state_at(block_position),
        Some(block_state)
    );
}

#[test]
fn block_replacement_uses_generated_flags_and_registered_self_replacement_rules() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    world.register_block_placement_rule(SelfReplaceableRule {
        source_block: Block::STONE,
    });
    let replacement = BlockReplacement::new(
        Block::STONE,
        crate::events::player_block_interact::BlockFace::Top,
        (0.25, 0.5, 0.75),
        false,
        spinel_registry::Material::STONE,
    );

    assert!(Block::SHORT_GRASS.is_replaceable());
    assert!(!Block::STONE.is_replaceable());
    assert!(world.block_is_self_replaceable(replacement));
}

#[test]
fn neighbor_block_placement_rules_recompute_six_neighbors_until_max_update_distance() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let changed_position = BlockPosition::new(1, 64, 1);
    let first_neighbor = BlockPosition::new(2, 64, 1);
    let second_neighbor = BlockPosition::new(3, 64, 1);
    world.load_chunk(ChunkPosition::new(0, 0)).unwrap();
    world.set_block(first_neighbor, Block::CHEST).unwrap();
    world.set_block(second_neighbor, Block::CHEST).unwrap();
    world.register_block_placement_rule(NeighborUpdateRule {
        source_block: Block::CHEST,
        updated_block: Block::TRAPPED_CHEST,
        max_distance: 1,
    });

    assert!(world.place_block_with_updates(
        BlockHandlerPlacement::new(Block::STONE, Block::AIR, world.uuid(), changed_position),
        true,
    ));

    assert_eq!(
        world.loaded_block_at(first_neighbor),
        Some(Block::TRAPPED_CHEST)
    );
    assert_eq!(world.loaded_block_at(second_neighbor), Some(Block::CHEST));
}

#[test]
fn block_mutation_dispatches_world_block_update_event_and_refreshes_timestamp() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let event_count = Arc::new(AtomicUsize::new(0));
    let listener_count = event_count.clone();
    let block_position = BlockPosition::new(1, 64, 1);
    let previous_change_time = world.last_block_change_time();

    world
        .event_node()
        .listen("WorldBlockUpdateEvent", move |_| {
            listener_count.fetch_add(1, Ordering::SeqCst);
        });
    world.set_block(block_position, Block::STONE).unwrap();

    assert_eq!(event_count.load(Ordering::SeqCst), 1);
    assert!(world.last_block_change_time() >= previous_change_time);
    assert!(world.block_change_guard_contains(block_position, Block::STONE));
}

#[test]
fn batched_block_mutation_applies_all_states_and_dispatches_each_block_event() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let event_count = Arc::new(AtomicUsize::new(0));
    let listener_count = event_count.clone();
    let first_position = BlockPosition::new(1, 64, 1);
    let second_position = BlockPosition::new(2, 64, 1);
    world
        .event_node()
        .listen("WorldBlockUpdateEvent", move |_| {
            listener_count.fetch_add(1, Ordering::SeqCst);
        });
    let block_states = [
        (first_position, Block::STONE.default_state()),
        (second_position, Block::DIRT.default_state()),
    ];

    let changed_block_count = world.set_block_states(&block_states).unwrap();

    assert_eq!(changed_block_count, 2);
    assert_eq!(
        world.loaded_block_state_at(first_position),
        Some(Block::STONE.default_state())
    );
    assert_eq!(
        world.loaded_block_state_at(second_position),
        Some(Block::DIRT.default_state())
    );
    assert_eq!(event_count.load(Ordering::SeqCst), 2);
}

#[test]
fn world_tick_clears_changed_block_recursion_guard() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let block_position = BlockPosition::new(1, 64, 1);

    world.set_block(block_position, Block::STONE).unwrap();
    assert!(world.block_change_guard_contains(block_position, Block::STONE));
    world.tick();

    assert!(!world.block_change_guard_contains(block_position, Block::STONE));
}

#[test]
fn block_entity_data_packet_is_sent_to_chunk_viewers_after_block_entity_capable_write() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let chunk_position = ChunkPosition::new(0, 0);
    let block_position = BlockPosition::new(1, 64, 1);
    let mut client = test_client();
    client.state = ConnectionState::Play;
    client.enable_outbound_packet_queue();
    let mut player = Player::new(
        Uuid::nil(),
        "Viewer".to_string(),
        0,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25565),
    );
    let player_id = player.get_entity_id();
    player.set_client(&mut client);
    player.mark_entered_world();
    world.load_chunk(chunk_position).unwrap();
    world
        .load_chunk(chunk_position)
        .unwrap()
        .add_viewer(player_id);
    world.add_entity(Entity::Player(player));

    world.set_block(block_position, Block::CHEST).unwrap();

    assert_eq!(
        client.queued_outbound_packet_ids(),
        vec![BlockUpdatePacket::get_id(), BlockEntityDataPacket::get_id()]
    );
}

#[test]
fn block_entity_refresh_sends_special_block_data_for_failed_digging_resync() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let mut client = test_client();
    client.state = ConnectionState::Play;
    client.enable_outbound_packet_queue();
    let chunk_position = ChunkPosition::new(0, 0);
    let block_position = BlockPosition::new(1, 64, 1);
    let mut nbt = NbtCompound::new();
    nbt.insert("custom_name".to_string(), Nbt::String("Chest".to_string()));

    world.load_chunk(chunk_position).unwrap();
    world
        .set_block_instance(
            block_position,
            BlockInstance::from(Block::CHEST).with_nbt(Some(nbt)),
        )
        .unwrap();

    world
        .refresh_block_entity_for_player(&mut client, block_position)
        .unwrap();

    assert_eq!(
        client.queued_outbound_packet_ids(),
        vec![BlockEntityDataPacket::get_id()]
    );
}

#[test]
fn block_entity_data_follows_the_written_block_value_and_is_removed_on_break() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let block_position = BlockPosition::new(1, 64, 1);
    let chunk_position = ChunkPosition::new(0, 0);
    let player = Player::new(
        Uuid::nil(),
        "Breaker".to_string(),
        0,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25565),
    );
    let player_id = player.get_entity_id();
    let mut nbt = NbtCompound::new();
    nbt.insert("custom".to_string(), Nbt::Int(4));

    world.load_chunk(chunk_position).unwrap();
    world.add_entity(Entity::Player(player));
    world
        .set_block_instance(
            block_position,
            BlockInstance::from(Block::CHEST).with_nbt(Some(nbt.clone())),
        )
        .unwrap();

    assert_eq!(
        world
            .chunk(chunk_position)
            .unwrap()
            .block_entity(block_position)
            .map(|block_entity| block_entity.nbt()),
        Some(&nbt)
    );

    assert!(world.place_block(BlockHandlerPlacement::new(
        Block::TRAPPED_CHEST,
        Block::CHEST,
        world.uuid(),
        block_position,
    )));

    assert_eq!(
        world
            .chunk(chunk_position)
            .unwrap()
            .block_entity(block_position)
            .map(|block_entity| (
                block_entity.block_entity_type(),
                block_entity.nbt().is_empty()
            )),
        Some((BlockEntityType::TrappedChest, true))
    );

    assert!(world.break_block(
        player_id,
        block_position,
        crate::events::player_block_interact::BlockFace::Top,
    ));
    assert!(
        world
            .chunk(chunk_position)
            .unwrap()
            .block_entity(block_position)
            .is_none()
    );
}

#[test]
fn block_entity_packet_uses_registry_type_and_handler_client_tag_filter() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let chunk_position = ChunkPosition::new(0, 0);
    let block_position = BlockPosition::new(1, 64, 1);
    let mut client = test_client();
    client.state = ConnectionState::Play;
    client.enable_outbound_packet_queue();
    let mut player = Player::new(
        Uuid::nil(),
        "Viewer".to_string(),
        0,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25565),
    );
    let player_id = player.get_entity_id();
    let mut block_entity_nbt = NbtCompound::new();
    block_entity_nbt.insert("allowed".to_string(), Nbt::String("yes".to_string()));
    block_entity_nbt.insert("server_only".to_string(), Nbt::String("no".to_string()));
    player.set_client(&mut client);
    player.mark_entered_world();
    world.register_block_handler(Block::CHEST, FilteringBlockEntityHandler);
    world.load_chunk(chunk_position).unwrap();
    world
        .load_chunk(chunk_position)
        .unwrap()
        .add_viewer(player_id);
    world.add_entity(Entity::Player(player));

    world
        .set_block_instance(
            block_position,
            BlockInstance::from(Block::CHEST).with_nbt(Some(block_entity_nbt)),
        )
        .unwrap();

    let packet_ids = client.queued_outbound_packet_ids();
    let block_entity_payload = client
        .queued_outbound_packet_payloads()
        .into_iter()
        .find_map(|(packet_id, payload)| {
            (packet_id == BlockEntityDataPacket::get_id()).then_some(payload)
        })
        .unwrap();
    let decoded_packet =
        BlockEntityDataPacket::decode(&mut block_entity_payload.as_slice()).unwrap();
    let client_block_entity_nbt = world.client_block_entity_nbt_at(block_position).unwrap();

    assert_eq!(
        packet_ids,
        vec![BlockUpdatePacket::get_id(), BlockEntityDataPacket::get_id()]
    );
    assert_eq!(decoded_packet.block_entity_type.0, BlockEntityType::Chest);
    assert!(
        decoded_packet
            .data
            .0
            .as_ref()
            .is_some_and(|nbt| nbt.contains_key("allowed") && !nbt.contains_key("server_only"))
    );
    assert!(client_block_entity_nbt.contains_key("allowed"));
    assert!(!client_block_entity_nbt.contains_key("server_only"));
}

#[test]
fn place_block_sends_block_update_to_all_chunk_viewers() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let chunk_position = ChunkPosition::new(0, 0);
    let block_position = BlockPosition::new(1, 64, 1);
    let mut first_client = test_client();
    let mut second_client = test_client();
    first_client.state = ConnectionState::Play;
    second_client.state = ConnectionState::Play;
    first_client.enable_outbound_packet_queue();
    second_client.enable_outbound_packet_queue();
    let mut first_player = Player::new(
        Uuid::new_v4(),
        "FirstViewer".to_string(),
        0,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25565),
    );
    let mut second_player = Player::new(
        Uuid::new_v4(),
        "SecondViewer".to_string(),
        1,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25566),
    );
    let first_player_id = first_player.get_entity_id();
    let second_player_id = second_player.get_entity_id();
    first_player.set_client(&mut first_client);
    second_player.set_client(&mut second_client);
    first_player.mark_entered_world();
    second_player.mark_entered_world();
    world.load_chunk(chunk_position).unwrap();
    world
        .load_chunk(chunk_position)
        .unwrap()
        .add_viewer(first_player_id);
    world
        .load_chunk(chunk_position)
        .unwrap()
        .add_viewer(second_player_id);
    world.add_entity(Entity::Player(first_player));
    world.add_entity(Entity::Player(second_player));
    first_client.discard_queued_outbound_packets();
    second_client.discard_queued_outbound_packets();

    assert!(world.place_block(BlockHandlerPlacement::new(
        Block::STONE,
        Block::AIR,
        world.uuid(),
        block_position,
    )));

    assert_eq!(
        first_client.queued_outbound_packet_ids(),
        vec![BlockUpdatePacket::get_id()]
    );
    assert_eq!(
        second_client.queued_outbound_packet_ids(),
        vec![BlockUpdatePacket::get_id()]
    );
}

#[test]
fn break_block_sends_destroy_effect_to_chunk_viewers_except_breaker() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let chunk_position = ChunkPosition::new(0, 0);
    let block_position = BlockPosition::new(1, 64, 1);
    let mut breaker_client = test_client();
    let mut viewer_client = test_client();
    breaker_client.state = ConnectionState::Play;
    viewer_client.state = ConnectionState::Play;
    breaker_client.enable_outbound_packet_queue();
    viewer_client.enable_outbound_packet_queue();
    let mut breaker = Player::new(
        Uuid::new_v4(),
        "Breaker".to_string(),
        0,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25565),
    );
    let mut viewer = Player::new(
        Uuid::new_v4(),
        "Viewer".to_string(),
        1,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25566),
    );
    let breaker_id = breaker.get_entity_id();
    let viewer_id = viewer.get_entity_id();
    breaker.set_client(&mut breaker_client);
    viewer.set_client(&mut viewer_client);
    breaker.mark_entered_world();
    viewer.mark_entered_world();
    world.load_chunk(chunk_position).unwrap();
    world.set_block(block_position, Block::STONE).unwrap();
    world
        .load_chunk(chunk_position)
        .unwrap()
        .add_viewer(breaker_id);
    world
        .load_chunk(chunk_position)
        .unwrap()
        .add_viewer(viewer_id);
    world.add_entity(Entity::Player(breaker));
    world.add_entity(Entity::Player(viewer));
    breaker_client.discard_queued_outbound_packets();
    viewer_client.discard_queued_outbound_packets();

    assert!(world.break_block(
        breaker_id,
        block_position,
        crate::events::player_block_interact::BlockFace::Top,
    ));

    assert_eq!(
        breaker_client.queued_outbound_packet_ids(),
        vec![BlockUpdatePacket::get_id()]
    );
    assert_eq!(
        viewer_client.queued_outbound_packet_ids(),
        vec![BlockUpdatePacket::get_id(), WorldEventPacket::get_id()]
    );
}

#[test]
fn world_identity_and_pointers_resolve_world_uuid_like_reference() {
    let world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );

    assert_eq!(world.identity().uuid(), world.uuid());
    assert_eq!(world.pointers().uuid(), world.uuid());
    assert_eq!(world.pointers().identity(), world.identity());
}

#[test]
fn chunk_world_membership_and_viewer_chunk_send_match_reference_chunk_api() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let registries = Registries::new_vanilla();
    let chunk_position = ChunkPosition::new(0, 0);
    let player = Player::new(
        Uuid::nil(),
        "Viewer".to_string(),
        0,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25565),
    );
    let player_uuid = player.get_uuid();
    let player_id = player.get_entity_id();

    world.load_chunk(chunk_position).unwrap();
    world.chunk(chunk_position).unwrap().world().unwrap();
    world
        .load_chunk(chunk_position)
        .unwrap()
        .add_viewer(player_id);
    world.add_entity(Entity::Player(player));
    world
        .send_chunk_to_viewers(chunk_position, &registries)
        .unwrap();

    let player = world.player_by_uuid(player_uuid).unwrap();

    assert_eq!(
        world.chunk(chunk_position).unwrap().world(),
        Some(world.uuid())
    );
    assert_eq!(player.get_queued_chunk_count(), 1);
}

#[test]
fn chunk_unload_removes_players_and_generic_entities_in_unloaded_chunk() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let chunk_position = ChunkPosition::new(0, 0);
    let generic_entity = Entity::new(EntityType::ZOMBIE);
    let generic_entity_id = generic_entity.get_entity_id();
    let player = Player::new(
        Uuid::nil(),
        "ChunkPlayer".to_string(),
        0,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25565),
    );
    let player_uuid = player.get_uuid();

    world.load_chunk(chunk_position).unwrap();
    world.add_entity(generic_entity);
    world.add_entity(Entity::Player(player));

    assert!(world.get_entity(generic_entity_id).is_some());
    assert!(world.player_by_uuid(player_uuid).is_some());
    assert_eq!(world.chunk_entities(chunk_position).len(), 2);

    world.unload_chunk(chunk_position).unwrap();

    assert!(world.get_entity(generic_entity_id).is_none());
    assert!(world.player_by_uuid(player_uuid).is_none());
    assert!(world.chunk_entities(chunk_position).is_empty());
}

#[test]
fn world_manager_unregister_world_unloads_chunks_and_removes_registration() {
    let unload_count = Arc::new(AtomicUsize::new(0));
    let mut worlds = WorldManager::new();
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    world.set_chunk_loader(CountingUnloadLoader {
        unload_count: unload_count.clone(),
    });
    let world_uuid = world.uuid();

    worlds.register_world(world);
    worlds
        .world_mut(world_uuid)
        .unwrap()
        .load_chunk(ChunkPosition::new(0, 0))
        .unwrap();

    let unregistered_world = worlds.unregister_world(world_uuid).unwrap().unwrap();

    assert!(!unregistered_world.is_registered());
    assert!(worlds.world(world_uuid).is_none());
    assert_eq!(unload_count.load(Ordering::SeqCst), 1);
}

#[test]
fn world_manager_register_and_unregister_dispatch_world_events_in_order() {
    let event_order = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut worlds = WorldManager::new();
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let world_uuid = world.uuid();
    let register_order = event_order.clone();
    let unregister_order = event_order.clone();

    world.event_node().listen("WorldRegisterEvent", move |_| {
        register_order.lock().unwrap().push("register");
    });
    world.event_node().listen("WorldUnregisterEvent", move |_| {
        unregister_order.lock().unwrap().push("unregister");
    });
    worlds.register_world(world);
    worlds.unregister_world(world_uuid).unwrap().unwrap();

    assert_eq!(
        event_order.lock().unwrap().as_slice(),
        ["register", "unregister"]
    );
}

#[test]
fn world_manager_unregister_world_rejects_online_players() {
    let mut worlds = WorldManager::new();
    let world_uuid = worlds.create_world(spinel_registry::dimension_type::DimensionType::OVERWORLD);
    let mut client = test_client();
    let mut player = Player::new(
        Uuid::nil(),
        "Online".to_string(),
        0,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25565),
    );
    player.set_client(&mut client);
    worlds.add_entity(world_uuid, Entity::Player(player));

    let error = match worlds.unregister_world(world_uuid) {
        Ok(_) => panic!("online player unregister should fail"),
        Err(error) => error,
    };

    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    assert!(worlds.world(world_uuid).is_some());
}

#[test]
fn world_manager_resolves_entity_world_handle_through_world_collection() {
    let mut server = MinecraftServer::new();
    let world_uuid = server
        .world_manager
        .create_world(spinel_registry::dimension_type::DimensionType::OVERWORLD);
    let entity = Entity::new(spinel_registry::EntityType::ZOMBIE);
    let entity_id = entity.get_entity_id();
    server.world_manager.add_entity(world_uuid, entity);
    let server_ptr = &mut server as *mut MinecraftServer as usize;

    let world_handle = server
        .world_manager
        .entity_world(server_ptr, entity_id)
        .unwrap();

    assert_eq!(world_handle.uuid(), world_uuid);
}

struct CountingUnloadLoader {
    unload_count: Arc<AtomicUsize>,
}

impl ChunkLoader for CountingUnloadLoader {
    fn load_chunk(&self, _position: ChunkPosition) -> io::Result<Option<Chunk>> {
        Ok(None)
    }

    fn save_chunk(&self, _chunk: &Chunk) -> io::Result<()> {
        Ok(())
    }

    fn unload_chunk(&self, chunk: &mut Chunk) -> io::Result<()> {
        chunk.unload();
        self.unload_count.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}
#[test]
fn generic_entity_set_world_moves_between_worlds_after_target_chunk_load() {
    let mut worlds = WorldManager::new();
    let first_world =
        worlds.create_world(spinel_registry::dimension_type::DimensionType::OVERWORLD);
    let second_world =
        worlds.create_world(spinel_registry::dimension_type::DimensionType::OVERWORLD);
    let entity = Entity::new(EntityType::ZOMBIE);
    let entity_id = entity.get_entity_id();
    let target_position = EntityPosition::new(32.0, 70.0, -16.0, 90.0, 45.0);

    worlds.add_entity(first_world, entity);
    worlds
        .set_entity_world_at_position(entity_id, second_world, target_position)
        .unwrap();

    assert!(
        worlds
            .world(first_world)
            .unwrap()
            .get_entity(entity_id)
            .is_none()
    );
    assert_eq!(
        worlds
            .world(second_world)
            .unwrap()
            .get_entity(entity_id)
            .map(Entity::get_position),
        Some(target_position)
    );
    assert!(
        worlds
            .chunk_for_world(second_world, ChunkPosition::new(2, -1))
            .is_some()
    );
}

#[test]
fn generic_entity_set_world_point_and_default_position_match_reference_overloads() {
    let mut worlds = WorldManager::new();
    let first_world =
        worlds.create_world(spinel_registry::dimension_type::DimensionType::OVERWORLD);
    let second_world =
        worlds.create_world(spinel_registry::dimension_type::DimensionType::OVERWORLD);
    let third_world =
        worlds.create_world(spinel_registry::dimension_type::DimensionType::OVERWORLD);
    let mut entity = Entity::new(EntityType::ZOMBIE);
    let entity_id = entity.get_entity_id();
    entity.set_position(EntityPosition::new(1.0, 64.0, 1.0, 15.0, 30.0));

    worlds.add_entity(first_world, entity);
    worlds
        .set_entity_world_at_point(entity_id, second_world, BlockPosition::new(5, 66, 7))
        .unwrap();
    worlds.set_entity_world(entity_id, third_world).unwrap();

    let entity = worlds
        .world(third_world)
        .unwrap()
        .get_entity(entity_id)
        .unwrap();

    assert_eq!(entity.get_position().get_x(), 5.0);
    assert_eq!(entity.get_position().get_y(), 66.0);
    assert_eq!(entity.get_position().get_z(), 7.0);
    assert_eq!(entity.get_position().get_yaw(), 15.0);
    assert_eq!(entity.get_position().get_pitch(), 30.0);
}

#[test]
fn player_set_world_rejects_same_world_and_completes_after_chunk_loading() {
    let mut server = MinecraftServer::new();
    let first_world = server
        .world_manager
        .create_world(spinel_registry::dimension_type::DimensionType::OVERWORLD);
    let second_world = server
        .world_manager
        .create_world(spinel_registry::dimension_type::DimensionType::OVERWORLD);
    server
        .world_manager
        .world_mut(second_world)
        .unwrap()
        .set_view_distance(0);
    let mut client = test_client();
    client.state = ConnectionState::Play;
    client.enable_outbound_packet_queue();
    let mut player = Player::new(
        Uuid::nil(),
        "Player".to_string(),
        0,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25565),
    );
    player.set_client(&mut client);
    let player_uuid = player.get_uuid();
    server
        .world_manager
        .add_entity(first_world, Entity::Player(player));

    assert!(
        server
            .world_manager
            .set_player_world(player_uuid, first_world)
            .is_err()
    );
    let ticket = server
        .world_manager
        .set_player_world_at_position_future(
            player_uuid,
            second_world,
            EntityPosition::new(16.0, 65.0, 0.0, 0.0, 0.0),
        )
        .unwrap();

    assert_eq!(
        server.world_manager.pending_player_world_transition_count(),
        1
    );
    assert!(
        server
            .world_manager
            .world(second_world)
            .unwrap()
            .player_by_uuid(player_uuid)
            .is_none()
    );

    let registries = Registries::new_vanilla();
    let server_ptr = &mut server as *mut MinecraftServer as usize;
    for _ in 0..100 {
        server.world_manager.tick(&registries, server_ptr);
        if server
            .world_manager
            .player_world_transition_is_complete(ticket)
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let transition_is_incomplete = server
        .world_manager
        .player_world_transition_is_complete(ticket)
        == false;
    if transition_is_incomplete {
        server
            .world_manager
            .player_world_transition_result(ticket)
            .unwrap()
            .unwrap();
    }

    let player_world = server
        .world_manager
        .worlds()
        .iter()
        .find(|world| world.player_by_uuid(player_uuid).is_some())
        .map(World::uuid);
    assert_eq!(player_world, Some(second_world));
    let player = server
        .world_manager
        .world(second_world)
        .unwrap()
        .player_by_uuid(player_uuid)
        .unwrap();

    assert_eq!(
        server.world_manager.pending_player_world_transition_count(),
        0
    );
    assert_eq!(player.get_position().get_x(), 16.0);
}

#[test]
fn inactive_player_set_world_default_uses_respawn_point() {
    let mut server = MinecraftServer::new();
    let target_world = server
        .world_manager
        .create_world(spinel_registry::dimension_type::DimensionType::OVERWORLD);
    server
        .world_manager
        .world_mut(target_world)
        .unwrap()
        .set_view_distance(0);
    let mut client = test_client();
    client.state = ConnectionState::Play;
    client.enable_outbound_packet_queue();
    let mut player = Player::new(Uuid::new_v4(), "Inactive".to_string(), 0, client.addr);
    let player_uuid = player.get_uuid();
    player.set_client(&mut client);
    player.set_respawn_point(PlayerSpawnPoint::new(32.0, 70.0, -16.0, 45.0, 20.0));

    assert!(server.world_manager.add_inactive_player(player));

    let ticket = server
        .world_manager
        .set_player_world_future(player_uuid, target_world)
        .unwrap();
    let registries = Registries::new_vanilla();
    let server_ptr = &mut server as *mut MinecraftServer as usize;
    server.world_manager.tick(&registries, server_ptr);

    let player = server
        .world_manager
        .world(target_world)
        .unwrap()
        .player_by_uuid(player_uuid)
        .unwrap();

    assert!(
        server
            .world_manager
            .player_world_transition_is_complete(ticket)
    );
    assert_eq!(player.get_position().get_x(), 32.0);
    assert_eq!(player.get_position().get_y(), 70.0);
    assert_eq!(player.get_position().get_z(), -16.0);
    assert_eq!(player.get_position().get_yaw(), 45.0);
    assert_eq!(player.get_position().get_pitch(), 20.0);
    assert!(server.world_manager.inactive_player(player_uuid).is_none());

    let packet_ids = client.queued_outbound_packet_ids();
    assert!(!packet_ids.contains(&RespawnPacket::get_id()));
    assert_packet_order(
        &packet_ids,
        &[
            SetChunkCacheCenterPacket::get_id(),
            SyncPlayerPositionPacket::get_id(),
            GameEventPacket::get_id(),
        ],
    );
}

#[test]
fn player_set_world_future_completes_after_spawn_packets_and_viewer_refresh() {
    let mut server = MinecraftServer::new();
    let first_world = server
        .world_manager
        .create_world(spinel_registry::dimension_type::DimensionType::THE_NETHER);
    let second_world = server
        .world_manager
        .create_world(spinel_registry::dimension_type::DimensionType::OVERWORLD);
    server
        .world_manager
        .world_mut(second_world)
        .unwrap()
        .set_view_distance(0);
    let mut moving_client = test_client();
    let mut old_viewer_client = test_client();
    let mut new_viewer_client = test_client();
    moving_client.state = ConnectionState::Play;
    old_viewer_client.state = ConnectionState::Play;
    new_viewer_client.state = ConnectionState::Play;
    moving_client.enable_outbound_packet_queue();
    old_viewer_client.enable_outbound_packet_queue();
    new_viewer_client.enable_outbound_packet_queue();
    let mut moving_player =
        Player::new(Uuid::new_v4(), "Moving".to_string(), 0, moving_client.addr);
    let mut old_viewer = Player::new(
        Uuid::new_v4(),
        "OldViewer".to_string(),
        1,
        old_viewer_client.addr,
    );
    let mut new_viewer = Player::new(
        Uuid::new_v4(),
        "NewViewer".to_string(),
        2,
        new_viewer_client.addr,
    );
    let moving_player_uuid = moving_player.get_uuid();
    moving_player.set_client(&mut moving_client);
    old_viewer.set_client(&mut old_viewer_client);
    new_viewer.set_client(&mut new_viewer_client);
    moving_player.mark_entered_world();
    old_viewer.mark_entered_world();
    new_viewer.mark_entered_world();
    server
        .world_manager
        .add_entity(first_world, Entity::Player(moving_player));
    server
        .world_manager
        .add_entity(first_world, Entity::Player(old_viewer));
    server
        .world_manager
        .add_entity(second_world, Entity::Player(new_viewer));
    server
        .world_manager
        .world_mut(first_world)
        .unwrap()
        .process_pending_entity_visibility_refreshes()
        .unwrap();
    server
        .world_manager
        .world_mut(second_world)
        .unwrap()
        .process_pending_entity_visibility_refreshes()
        .unwrap();
    moving_client.discard_queued_outbound_packets();
    old_viewer_client.discard_queued_outbound_packets();
    new_viewer_client.discard_queued_outbound_packets();

    let ticket = server
        .world_manager
        .set_player_world_at_position_future(
            moving_player_uuid,
            second_world,
            EntityPosition::new(1.0, 65.0, 1.0, 0.0, 0.0),
        )
        .unwrap();

    assert!(
        !server
            .world_manager
            .player_world_transition_is_complete(ticket)
    );

    let registries = Registries::new_vanilla();
    let server_ptr = &mut server as *mut MinecraftServer as usize;
    server.world_manager.tick(&registries, server_ptr);

    assert!(
        server
            .world_manager
            .player_world_transition_is_complete(ticket)
    );
    assert_packet_order(
        &old_viewer_client.queued_outbound_packet_ids(),
        &[
            PlayerInfoRemovePacket::get_id(),
            RemoveEntitiesPacket::get_id(),
        ],
    );
    assert!(
        new_viewer_client
            .queued_outbound_packet_ids()
            .contains(&PlayerInfoUpdatePacket::get_id())
    );
    let moving_packets = moving_client.queued_outbound_packet_ids();
    assert!(!moving_packets.contains(&LoginPlayPacket::get_id()));
    assert_packet_order(
        &moving_packets,
        &[
            RespawnPacket::get_id(),
            SetChunkCacheCenterPacket::get_id(),
            SyncPlayerPositionPacket::get_id(),
            SetDefaultSpawnPositionPacket::get_id(),
            InitializeWorldBorderPacket::get_id(),
            SetTimePacket::get_id(),
        ],
    );
}

#[test]
fn same_dimension_player_set_world_does_not_send_respawn_packet() {
    let mut server = MinecraftServer::new();
    let first_world = server
        .world_manager
        .create_world(spinel_registry::dimension_type::DimensionType::OVERWORLD);
    let second_world = server
        .world_manager
        .create_world(spinel_registry::dimension_type::DimensionType::OVERWORLD);
    server
        .world_manager
        .world_mut(second_world)
        .unwrap()
        .set_view_distance(0);
    server
        .world_manager
        .world_mut(second_world)
        .unwrap()
        .set_weather(Weather::THUNDER);
    let mut client = test_client();
    client.state = ConnectionState::Play;
    client.enable_outbound_packet_queue();
    let mut player = Player::new(Uuid::new_v4(), "Moving".to_string(), 0, client.addr);
    let player_uuid = player.get_uuid();
    player.set_client(&mut client);
    player.mark_entered_world();
    server
        .world_manager
        .add_entity(first_world, Entity::Player(player));

    server
        .world_manager
        .set_player_world_at_position(
            player_uuid,
            second_world,
            EntityPosition::new(1.0, 65.0, 1.0, 0.0, 0.0),
        )
        .unwrap();
    let registries = Registries::new_vanilla();
    let server_ptr = &mut server as *mut MinecraftServer as usize;
    server.world_manager.tick(&registries, server_ptr);

    let packet_ids = client.queued_outbound_packet_ids();
    assert!(!packet_ids.contains(&RespawnPacket::get_id()));
    assert_packet_order(
        &packet_ids,
        &[
            InitializeWorldBorderPacket::get_id(),
            SetTimePacket::get_id(),
            GameEventPacket::get_id(),
            GameEventPacket::get_id(),
            GameEventPacket::get_id(),
            SetChunkCacheCenterPacket::get_id(),
            SyncPlayerPositionPacket::get_id(),
        ],
    );
}

#[test]
fn shared_world_registration_linking_and_chunk_delegation_match_reference_shape() {
    let mut worlds = WorldManager::new();
    let source_world =
        worlds.create_world(spinel_registry::dimension_type::DimensionType::OVERWORLD);
    let shared_world = worlds.create_shared_world(source_world).unwrap();
    let chunk_position = ChunkPosition::new(3, -2);

    assert!(worlds.shared_world(shared_world).unwrap().is_registered());
    assert!(worlds.worlds_are_linked(source_world, shared_world));
    worlds
        .load_chunk_for_world(shared_world, chunk_position)
        .unwrap();
    assert!(
        worlds
            .chunk_for_world(source_world, chunk_position)
            .is_some()
    );
    assert!(
        worlds
            .chunk_for_world(shared_world, chunk_position)
            .is_some()
    );
    assert!(
        worlds
            .save_chunk_for_world(shared_world, chunk_position)
            .unwrap()
    );
    worlds.save_chunks_for_world(shared_world).unwrap();
    assert!(
        worlds
            .generate_chunk_for_world(shared_world, chunk_position)
            .unwrap()
    );
    assert!(
        worlds
            .unload_chunk_for_world(shared_world, chunk_position)
            .unwrap()
    );
    assert!(
        worlds
            .chunk_for_world(source_world, chunk_position)
            .is_none()
    );
    assert!(worlds.world(source_world).unwrap().has_shared_worlds());
    assert_eq!(
        worlds.world(source_world).unwrap().shared_worlds(),
        &[shared_world]
    );
    assert_eq!(
        worlds
            .shared_world(shared_world)
            .unwrap()
            .world()
            .source_world(),
        Some(source_world)
    );
}

#[test]
fn world_copy_preserves_loaded_chunks_tags_dimension_and_source_world() {
    let mut worlds = WorldManager::new();
    let source_world =
        worlds.create_world(spinel_registry::dimension_type::DimensionType::OVERWORLD);
    let chunk_position = ChunkPosition::new(1, -1);
    let block_position = BlockPosition::new(17, 64, -1);
    let copied_marker = Tag::<i32>::integer("copied_marker");
    {
        let world = worlds.world_mut(source_world).unwrap();
        world.set_tag(&copied_marker, Some(12));
        world.load_chunk(chunk_position).unwrap();
        world.set_block(block_position, Block::STONE).unwrap();
    }

    let copied_world = worlds.copy_world(source_world).unwrap();
    let copied = worlds.world(copied_world).unwrap();

    assert_ne!(copied_world, source_world);
    assert_eq!(copied.source_world(), Some(source_world));
    assert_eq!(copied.get_tag(&copied_marker), Some(12));
    assert_eq!(
        copied.chunk(chunk_position).unwrap().block(block_position),
        Block::STONE
    );
    assert_eq!(
        copied.chunk(chunk_position).unwrap().world(),
        Some(copied_world)
    );
}

#[test]
fn world_manager_worlds_include_normal_and_shared_worlds_as_owned_snapshot() {
    let mut worlds = WorldManager::new();
    let source_world =
        worlds.create_world(spinel_registry::dimension_type::DimensionType::OVERWORLD);
    let shared_world = worlds.create_shared_world(source_world).unwrap();
    let world_uuids = worlds.world_uuids();

    assert!(world_uuids.contains(&source_world));
    assert!(world_uuids.contains(&shared_world));
    assert_eq!(world_uuids.len(), 2);
}

#[test]
fn linked_shared_world_same_chunk_player_transition_skips_chunk_refresh() {
    let mut server = MinecraftServer::new();
    let source_world = server
        .world_manager
        .create_world(spinel_registry::dimension_type::DimensionType::OVERWORLD);
    let shared_world = server
        .world_manager
        .create_shared_world(source_world)
        .unwrap();
    let player = Player::new(
        Uuid::nil(),
        "Player".to_string(),
        0,
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25565),
    );
    let player_uuid = player.get_uuid();

    server
        .world_manager
        .add_entity(source_world, Entity::Player(player));
    server
        .world_manager
        .set_player_world_at_position(
            player_uuid,
            shared_world,
            EntityPosition::new(1.0, 64.0, 1.0, 0.0, 0.0),
        )
        .unwrap();

    let registries = Registries::new_vanilla();
    let server_ptr = &mut server as *mut MinecraftServer as usize;
    server.world_manager.tick(&registries, server_ptr);

    let player = server
        .world_manager
        .world(shared_world)
        .unwrap()
        .player_by_uuid(player_uuid)
        .unwrap();

    assert_eq!(player.get_queued_chunk_count(), 0);
    assert!(
        server
            .world_manager
            .worlds_are_linked(source_world, shared_world)
    );
}

#[test]
fn world_snapshot_preserves_world_chunk_entity_and_tag_state_after_mutation() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let world_tag = Tag::<i32>::integer("snapshot_world");
    let chunk_tag = Tag::<i32>::integer("snapshot_chunk");
    let chunk_position = ChunkPosition::new(0, 0);
    let block_position = BlockPosition::new(1, 64, 1);
    let entity = Entity::new(EntityType::ZOMBIE);
    let entity_id = entity.get_entity_id();

    world.set_tag(&world_tag, Some(5));
    world.load_chunk(chunk_position).unwrap();
    world
        .load_chunk(chunk_position)
        .unwrap()
        .set_tag(&chunk_tag, Some(8));
    world.set_block(block_position, Block::STONE).unwrap();
    world.add_entity(entity);

    let snapshot = world.update_snapshot();

    world.set_tag(&world_tag, Some(10));
    world
        .load_chunk(chunk_position)
        .unwrap()
        .set_tag(&chunk_tag, Some(16));
    world.set_block(block_position, Block::DIRT).unwrap();

    let chunk_snapshot = snapshot.chunk(chunk_position).unwrap();
    assert_eq!(snapshot.world(), world.uuid());
    assert_eq!(snapshot.name(), world.name());
    assert_eq!(snapshot.get_dimension_type(), world.get_dimension_type());
    assert_eq!(snapshot.get_tag(&world_tag), Some(5));
    assert_eq!(chunk_snapshot.get_tag(&chunk_tag), Some(8));
    assert_eq!(chunk_snapshot.block(block_position), Block::STONE);
    assert_eq!(chunk_snapshot.entity_ids(), &[entity_id]);
    assert_eq!(snapshot.entity_ids(), &[entity_id]);
    assert_eq!(snapshot.chunks().count(), 1);
}

#[test]
fn unchanged_world_snapshots_share_chunk_section_storage_until_mutation() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let chunk_position = ChunkPosition::new(0, 0);
    let block_position = BlockPosition::new(1, 64, 1);
    world.load_chunk(chunk_position).unwrap();

    let first_snapshot = world.update_snapshot();
    let second_snapshot = world.update_snapshot();
    let first_chunk_snapshot = first_snapshot.chunk(chunk_position).unwrap();
    let second_chunk_snapshot = second_snapshot.chunk(chunk_position).unwrap();
    let live_chunk_section_storage = world
        .chunk(chunk_position)
        .unwrap()
        .section_storage_address();

    assert_eq!(
        first_chunk_snapshot.section_storage_address(),
        second_chunk_snapshot.section_storage_address()
    );
    assert_eq!(
        first_chunk_snapshot.section_storage_address(),
        live_chunk_section_storage
    );

    world.set_block(block_position, Block::STONE).unwrap();

    let changed_snapshot = world.update_snapshot();
    let changed_chunk_snapshot = changed_snapshot.chunk(chunk_position).unwrap();

    assert_ne!(
        first_chunk_snapshot.section_storage_address(),
        changed_chunk_snapshot.section_storage_address()
    );
    assert_eq!(first_chunk_snapshot.block(block_position), Block::AIR);
    assert_eq!(changed_chunk_snapshot.block(block_position), Block::STONE);
}

#[test]
fn sequential_world_snapshots_reuse_chunk_map_storage() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("snapshot_cache"),
    );
    world.load_chunk(ChunkPosition::new(0, 0)).unwrap();

    let first_snapshot = world.update_snapshot();
    let first_storage_address = first_snapshot.chunk_map_storage_address();
    drop(first_snapshot);
    let second_snapshot = world.update_snapshot();

    assert_eq!(
        first_storage_address,
        second_snapshot.chunk_map_storage_address()
    );
}

#[test]
#[ignore]
fn measure_world_snapshot_chunk_cache() {
    let chunk_count = 1024usize;
    let cached_snapshot_count = 256usize;
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("snapshot_cache_measurement"),
    );
    (0..chunk_count).for_each(|chunk_index| {
        world
            .load_chunk(ChunkPosition::new(chunk_index as i32, 0))
            .unwrap();
    });

    let cold_snapshot_started_at = std::time::Instant::now();
    let cold_snapshot = world.update_snapshot();
    let cold_snapshot_elapsed = cold_snapshot_started_at.elapsed();
    let chunk_map_storage_address = cold_snapshot.chunk_map_storage_address();
    drop(cold_snapshot);

    let cached_snapshots_started_at = std::time::Instant::now();
    for _ in 0..cached_snapshot_count {
        let snapshot = world.update_snapshot();
        assert_eq!(
            snapshot.chunk_map_storage_address(),
            chunk_map_storage_address
        );
    }
    let cached_snapshots_elapsed = cached_snapshots_started_at.elapsed();

    eprintln!(
        "world snapshot chunks: count={} cold={:?} cached_count={} cached_total={:?} cached_ns_per_op={:.2}",
        chunk_count,
        cold_snapshot_elapsed,
        cached_snapshot_count,
        cached_snapshots_elapsed,
        cached_snapshots_elapsed.as_nanos() as f64 / cached_snapshot_count as f64
    );
}

#[test]
fn completed_chunk_load_ticket_remains_complete_without_world_history() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let chunk_position = ChunkPosition::new(0, 0);
    let ticket = world.load_chunk_future(chunk_position).unwrap();

    while !world.complete_chunk_load(&ticket).unwrap() {}

    assert!(ticket.is_completed());
    assert!(world.unload_chunk(chunk_position).unwrap());
    assert!(ticket.is_completed());
}

fn test_client() -> Client {
    let listener = TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)).unwrap();
    let addr = listener.local_addr().unwrap();
    let stream = TcpStream::connect(addr).unwrap();
    let (_peer_stream, _) = listener.accept().unwrap();
    Client::new(stream, addr)
}

fn assert_packet_order(packet_ids: &[i32], expected_order: &[i32]) {
    let mut packet_index = 0;
    for expected_packet_id in expected_order {
        let Some(relative_index) = packet_ids[packet_index..]
            .iter()
            .position(|packet_id| packet_id == expected_packet_id)
        else {
            panic!("packet {expected_packet_id} missing from {packet_ids:?}");
        };
        packet_index += relative_index + 1;
    }
}

#[derive(Default)]
struct BlockHandlerCounts {
    place_count: AtomicUsize,
    destroy_count: AtomicUsize,
    interact_count: AtomicUsize,
    touch_count: AtomicUsize,
    tick_count: AtomicUsize,
}

struct DataAwareExplosionSupplier {
    observed_data: Arc<AtomicBool>,
}

impl crate::world::ExplosionSupplier for DataAwareExplosionSupplier {
    fn create_explosion(&self, center: EntityPosition, strength: f32) -> Explosion {
        Explosion::new(center, strength, Vec::new())
    }

    fn create_explosion_with_data(
        &self,
        center: EntityPosition,
        strength: f32,
        additional_data: Option<&NbtCompound>,
    ) -> Explosion {
        if additional_data.is_some_and(|data| data.contains_key("custom")) {
            self.observed_data.store(true, Ordering::SeqCst);
        }
        self.create_explosion(center, strength)
    }
}

struct FilteringBlockEntityHandler;

impl BlockHandler for FilteringBlockEntityHandler {
    fn key(&self) -> &Identifier {
        static KEY: std::sync::LazyLock<Identifier> =
            std::sync::LazyLock::new(|| Identifier::minecraft("filtered_chest"));
        &KEY
    }

    fn block_entity_tags(&self) -> Vec<Tag<Nbt>> {
        vec![Tag::nbt("allowed")]
    }

    fn block_entity_action(&self) -> i8 {
        BlockEntityType::TrappedChest.id() as i8
    }
}

struct CountingBlockHandler {
    key: Identifier,
    counts: Arc<BlockHandlerCounts>,
    tickable: bool,
}

struct ReplaceOnPlaceRule {
    source_block: Block,
    placed_block: Block,
}

struct SelfReplaceableRule {
    source_block: Block,
}

struct NeighborUpdateRule {
    source_block: Block,
    updated_block: Block,
    max_distance: i32,
}

impl BlockHandler for CountingBlockHandler {
    fn key(&self) -> &Identifier {
        &self.key
    }

    fn on_place(&self, placement: BlockHandlerPlacement) {
        assert_eq!(placement.block(), Block::CHEST);
        self.counts.place_count.fetch_add(1, Ordering::SeqCst);
    }

    fn on_destroy(&self, destroy: BlockHandlerDestroy) {
        assert_eq!(destroy.block(), Block::CHEST);
        assert_eq!(destroy.new_block(), Block::AIR);
        self.counts.destroy_count.fetch_add(1, Ordering::SeqCst);
    }

    fn on_interact(&self, interaction: crate::world::BlockHandlerInteraction) -> bool {
        assert_eq!(interaction.block(), Block::CHEST);
        self.counts.interact_count.fetch_add(1, Ordering::SeqCst);
        false
    }

    fn on_touch(&self, touch: crate::world::BlockHandlerTouch) {
        assert_eq!(touch.block(), Block::CHEST);
        self.counts.touch_count.fetch_add(1, Ordering::SeqCst);
    }

    fn tick(&self, tick: BlockHandlerTick) {
        assert_eq!(tick.block(), Block::CHEST);
        self.counts.tick_count.fetch_add(1, Ordering::SeqCst);
    }

    fn is_tickable(&self) -> bool {
        self.tickable
    }
}

impl BlockPlacementRule for ReplaceOnPlaceRule {
    fn block(&self) -> Block {
        self.source_block
    }

    fn block_place(&self, placement: BlockPlacementState) -> Option<crate::world::BlockState> {
        assert_eq!(placement.block(), self.source_block);
        Some(self.placed_block.default_state())
    }
}

impl BlockPlacementRule for SelfReplaceableRule {
    fn block(&self) -> Block {
        self.source_block
    }

    fn block_place(&self, placement: BlockPlacementState) -> Option<crate::world::BlockState> {
        Some(placement.block_state())
    }

    fn is_self_replaceable(&self, replacement: BlockReplacement) -> bool {
        replacement.block() == self.source_block
            && replacement.block_face() == crate::events::player_block_interact::BlockFace::Top
            && replacement.cursor_position() == (0.25, 0.5, 0.75)
            && !replacement.is_offset()
            && replacement.material() == &spinel_registry::Material::STONE
    }
}

impl BlockPlacementRule for NeighborUpdateRule {
    fn block(&self) -> Block {
        self.source_block
    }

    fn block_place(&self, placement: BlockPlacementState) -> Option<crate::world::BlockState> {
        Some(placement.block_state())
    }

    fn block_update(&self, update: BlockUpdateState) -> crate::world::BlockState {
        assert_eq!(update.current_block(), self.source_block);
        self.updated_block.default_state()
    }

    fn max_update_distance(&self) -> i32 {
        self.max_distance
    }
}
