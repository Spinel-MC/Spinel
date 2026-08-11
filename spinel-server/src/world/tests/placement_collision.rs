use crate::entity::{Entity, EntityPosition, GenericEntity};
use crate::world::{Block, BlockPosition, World};
use spinel_network::types::Identifier;
use spinel_registry::EntityType;

#[test]
fn placement_collision_uses_the_candidate_block_shape() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("placement_collision_test"),
    );
    let mut entity = GenericEntity::new(EntityType::ZOMBIE);
    entity.set_position(EntityPosition::new(0.95, 64.0, 0.5, 0.0, 0.0));
    let entity_id = entity.get_entity_id();
    world.add_entity(Entity::Generic(entity));

    let placement_position = BlockPosition::new(0, 64, 0);
    let horizontal_chain_state = Block::IRON_CHAIN
        .default_state()
        .with_property("axis", "x")
        .unwrap();

    assert_eq!(
        world.block_placement_collision_entity_for_state(
            placement_position,
            Block::IRON_CHAIN.default_state(),
        ),
        None
    );
    assert_eq!(
        world.block_placement_collision_entity_for_state(
            placement_position,
            horizontal_chain_state,
        ),
        Some(entity_id)
    );
    assert_eq!(
        world.block_placement_collision_entity_for_state(
            placement_position,
            Block::STONE.default_state(),
        ),
        Some(entity_id)
    );
}

#[test]
fn placement_collision_uses_minestom_boundary_epsilon() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("placement_collision_epsilon_test"),
    );
    let mut entity = GenericEntity::new(EntityType::ZOMBIE);
    entity.set_position(EntityPosition::new(1.29999975, 64.0, 0.5, 0.0, 0.0));
    world.add_entity(Entity::Generic(entity));

    assert_eq!(
        world.block_placement_collision_entity_for_state(
            BlockPosition::new(0, 64, 0),
            Block::STONE.default_state(),
        ),
        None
    );
}
