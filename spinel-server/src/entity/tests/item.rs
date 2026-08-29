use crate::entity::physics::EntityMovementPacket;
use crate::entity::{EntitySynchronizationMode, ItemEntity, ItemEntityPhysics};
use crate::world::{Block, BlockPosition, World};
use spinel_network::types::entity_metadata::MetadataValue;
use spinel_network::types::{Identifier, Vector3d, Velocity};
use spinel_registry::Material;
use std::time::Duration;

#[test]
fn item_entity_owns_stack_metadata_and_pickup_delay() {
    let mut item_entity = ItemEntity::new(spinel_registry::ItemStack::of(Material::DIAMOND));

    assert_eq!(
        item_entity.get_entity_meta_mut().get_item().material(),
        &Material::DIAMOND
    );
    assert!(matches!(
        item_entity
            .get_metadata()
            .get_value(&crate::entity::metadata::definitions::get_item_stack()),
        MetadataValue::Slot(_)
    ));
    assert_eq!(item_entity.spawn_packet().data, 0);
    let velocity = Velocity(Vector3d {
        x: 1.0,
        y: 2.0,
        z: 3.0,
    });
    item_entity.set_velocity(velocity);
    assert_eq!(
        item_entity.spawn_packet().velocity,
        Velocity(Vector3d {
            x: 0.05,
            y: 0.1,
            z: 0.15,
        })
    );
    item_entity.set_pickup_delay(Duration::from_secs(1));
    assert!(!item_entity.is_pickable());
    item_entity.set_pickable(false);
    item_entity.set_pickup_delay(Duration::ZERO);
    assert!(!item_entity.is_pickable());
}

#[test]
fn item_entity_physics_defaults_to_generic_and_can_select_vanilla() {
    let mut item_entity = ItemEntity::new(spinel_registry::ItemStack::of(Material::DIAMOND));

    assert_eq!(item_entity.get_physics(), ItemEntityPhysics::GenericPhysics);

    item_entity.set_physics(ItemEntityPhysics::VanillaPhysics);

    assert_eq!(item_entity.get_physics(), ItemEntityPhysics::VanillaPhysics);
}

#[test]
fn vanilla_item_physics_applies_gravity_before_movement_and_drag_after_movement() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    world
        .set_block(BlockPosition::new(0, 0, 0), Block::STONE)
        .unwrap();
    let snapshot = world.update_snapshot();
    let mut item_entity = ItemEntity::new(spinel_registry::ItemStack::of(Material::DIAMOND));
    item_entity.set_physics(ItemEntityPhysics::VanillaPhysics);
    item_entity.set_position(crate::entity::EntityPosition::new(0.5, 64.0, 0.5, 0.0, 0.0));

    item_entity.movement_tick(&snapshot);

    assert!((item_entity.get_position().get_y() - 63.96).abs() < 0.000001);
    assert!((item_entity.get_velocity().0.y - -0.784).abs() < 0.000001);
}

#[test]
fn vanilla_item_physics_stops_vertical_velocity_on_landing() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    world
        .set_block(BlockPosition::new(0, 63, 0), Block::STONE)
        .unwrap();
    let snapshot = world.update_snapshot();
    let mut item_entity = ItemEntity::new(spinel_registry::ItemStack::of(Material::DIAMOND));
    item_entity.set_physics(ItemEntityPhysics::VanillaPhysics);
    item_entity.set_position(crate::entity::EntityPosition::new(0.5, 64.1, 0.5, 0.0, 0.0));
    item_entity.set_velocity(Velocity(Vector3d {
        x: 0.0,
        y: -6.0,
        z: 0.0,
    }));

    item_entity.movement_tick(&snapshot);

    assert!(item_entity.is_on_ground());
    assert_eq!(item_entity.get_velocity().0.y, 0.0);
}

#[test]
fn vanilla_item_landing_reports_movement_before_the_next_physics_tick() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    world
        .set_block(BlockPosition::new(0, 63, 0), Block::STONE)
        .unwrap();
    let snapshot = world.update_snapshot();
    let mut item_entity = ItemEntity::new(spinel_registry::ItemStack::of(Material::DIAMOND));
    item_entity.set_physics(ItemEntityPhysics::VanillaPhysics);
    item_entity.set_synchronization_mode(EntitySynchronizationMode::VanillaSynchronization);
    item_entity.assign_world(world.uuid);
    item_entity.set_position(crate::entity::EntityPosition::new(0.5, 64.5, 0.5, 0.0, 0.0));
    item_entity.set_velocity(Velocity(Vector3d {
        x: 0.0,
        y: -30.0,
        z: 0.0,
    }));
    item_entity.synchronize_next_tick();

    item_entity.movement_before_tick();
    item_entity.movement_tick(&snapshot);
    let movement = item_entity
        .movement_before_tick()
        .expect("landing must report movement before the next physics tick");
    let (movement_packet, velocity_packet, _) = movement.into_packets();

    assert!(matches!(
        movement_packet,
        Some(EntityMovementPacket::Position(_))
            | Some(EntityMovementPacket::PositionAndRotation(_))
            | Some(EntityMovementPacket::PositionSync(_))
    ));
    assert!(velocity_packet.is_some());
}

#[test]
fn vanilla_item_synchronization_reports_initial_zero_relative_movement() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    world
        .load_chunk(crate::world::ChunkPosition::new(0, 0))
        .unwrap();
    let mut item_entity = ItemEntity::new(spinel_registry::ItemStack::of(Material::DIAMOND));
    item_entity.assign_world(world.uuid);
    item_entity.set_position(crate::entity::EntityPosition::new(0.5, 64.0, 0.5, 0.0, 0.0));
    item_entity.set_velocity(Velocity(Vector3d {
        x: 0.0,
        y: 4.0,
        z: 0.0,
    }));
    item_entity.set_synchronization_mode(EntitySynchronizationMode::VanillaSynchronization);

    let movement = item_entity
        .movement_before_tick()
        .expect("initial Vanilla tracker movement must be reported");
    let (movement_packet, velocity_packet, _) = movement.into_packets();
    let Some(EntityMovementPacket::Position(packet)) = movement_packet else {
        panic!("initial Vanilla item movement must use a position packet");
    };

    assert_eq!(packet.delta_x, 0);
    assert_eq!(packet.delta_y, 0);
    assert_eq!(packet.delta_z, 0);
    assert!(!packet.on_ground);
    assert!(velocity_packet.is_none());
}

#[test]
fn vanilla_item_physics_pushes_item_out_of_colliding_block() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    world
        .set_block(BlockPosition::new(0, 64, 0), Block::STONE)
        .unwrap();
    let snapshot = world.update_snapshot();
    let mut item_entity = ItemEntity::new(spinel_registry::ItemStack::of(Material::DIAMOND));
    item_entity.set_physics(ItemEntityPhysics::VanillaPhysics);
    item_entity.set_no_gravity(true);
    item_entity.set_position(crate::entity::EntityPosition::new(0.9, 64.5, 0.5, 0.0, 0.0));

    item_entity.movement_tick(&snapshot);

    assert!(item_entity.get_velocity().0.x > 0.0);
}

#[test]
fn generic_item_physics_does_not_use_vanilla_stuck_push() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    world
        .set_block(BlockPosition::new(0, 64, 0), Block::STONE)
        .unwrap();
    let snapshot = world.update_snapshot();
    let mut item_entity = ItemEntity::new(spinel_registry::ItemStack::of(Material::DIAMOND));
    item_entity.set_no_gravity(true);
    item_entity.set_position(crate::entity::EntityPosition::new(0.9, 64.5, 0.5, 0.0, 0.0));

    item_entity.movement_tick(&snapshot);

    assert!(item_entity.get_velocity().0.x <= 0.0);
}

#[test]
fn item_entity_landing_synchronizes_position_and_velocity_immediately() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    world
        .set_block(BlockPosition::new(0, 63, 0), Block::STONE)
        .unwrap();
    let snapshot = world.update_snapshot();
    let mut item_entity = ItemEntity::new(spinel_registry::ItemStack::of(Material::DIAMOND));
    item_entity.set_position(crate::entity::EntityPosition::new(0.5, 64.1, 0.5, 0.0, 0.0));
    item_entity.set_velocity(Velocity(Vector3d {
        x: 0.0,
        y: -2.0,
        z: 0.0,
    }));

    item_entity.movement_tick(&snapshot);
    item_entity.tick();

    assert!(item_entity.is_on_ground());
    assert!(item_entity.get_scheduled_position_sync_packet().is_some());
}
