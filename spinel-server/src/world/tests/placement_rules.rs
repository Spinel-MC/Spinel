use crate::entity::{Entity, EntityPosition, GenericEntity};
use crate::events::player_block_interact::BlockFace;
use crate::world::{
    Block, BlockHandlerPlacement, BlockPlacementRule, BlockPlacementState, BlockPosition,
    BlockState, World, WorldBorder,
};
use spinel_network::types::Identifier;
use spinel_registry::{EntityType, ItemStack, Material};

#[test]
fn world_border_and_entity_collision_reject_block_placement_like_reference() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    world.set_world_border(WorldBorder::new(4.0, 0.0, 0.0, 0, 0, 4).unwrap());
    let mut entity = GenericEntity::new(EntityType::ZOMBIE);
    entity.set_position(EntityPosition::new(0.5, 64.0, 0.5, 0.0, 0.0));

    assert!(world.block_position_is_inside_world_border(BlockPosition::new(1, 64, 1)));
    assert!(!world.block_position_is_inside_world_border(BlockPosition::new(3, 64, 0)));
    assert!(!world.block_position_has_placement_collision(BlockPosition::new(0, 64, 0)));

    world.add_entity(Entity::Generic(entity));

    assert!(world.block_position_has_placement_collision(BlockPosition::new(0, 64, 0)));
}
#[test]
fn flush_entity_top_does_not_reject_block_placement_above_it() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let mut entity = GenericEntity::new(EntityType::ZOMBIE);
    entity.set_position(EntityPosition::new(0.5, 64.05, 0.5, 0.0, 0.0));
    entity.set_bounding_box_dimensions(0.6, 1.95, 0.6);
    world.add_entity(Entity::Generic(entity));

    assert!(world.block_position_has_placement_collision(BlockPosition::new(0, 64, 0)));
    assert!(!world.block_position_has_placement_collision(BlockPosition::new(0, 66, 0)));
}

struct OakLogAxisPlacementRule;

impl BlockPlacementRule for OakLogAxisPlacementRule {
    fn block(&self) -> Block {
        Block::OAK_LOG
    }

    fn block_place(&self, placement: BlockPlacementState) -> Option<BlockState> {
        placement
            .block_state()
            .with_property("axis", "z")
            .or(Some(placement.block_state()))
    }
}

struct OakLogAxisTransitionRule;

impl BlockPlacementRule for OakLogAxisTransitionRule {
    fn block(&self) -> Block {
        Block::OAK_LOG
    }

    fn block_place(&self, placement: BlockPlacementState) -> Option<BlockState> {
        let axis = if placement.block_state() == Block::OAK_LOG.default_state() {
            "z"
        } else {
            "x"
        };
        placement.block_state().with_property("axis", axis)
    }
}

#[test]
fn placement_rule_stores_same_block_with_changed_state() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let block_position = BlockPosition::new(1, 64, 1);
    let initial_block_state = Block::OAK_LOG
        .default_state()
        .with_property("axis", "y")
        .unwrap();
    let expected_block_state = initial_block_state.with_property("axis", "z").unwrap();
    world.load_chunk(block_position.into()).unwrap();
    let placement_rule = OakLogAxisPlacementRule;
    assert_eq!(placement_rule.get_block(), Block::OAK_LOG);
    world.register_block_placement_rule(placement_rule);

    assert!(world.place_block_with_updates(
        BlockHandlerPlacement::new(
            initial_block_state,
            Block::AIR,
            world.uuid(),
            block_position,
        ),
        true,
    ));

    assert_eq!(
        world.loaded_block_state_at(block_position),
        Some(expected_block_state)
    );
}

#[test]
fn placement_state_preview_uses_the_state_that_will_be_stored() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let block_position = BlockPosition::new(1, 64, 1);
    let initial_block_state = Block::OAK_LOG
        .default_state()
        .with_property("axis", "y")
        .unwrap();
    let expected_block_state = initial_block_state.with_property("axis", "z").unwrap();
    world.register_block_placement_rule(OakLogAxisPlacementRule);
    let placement = BlockHandlerPlacement::new(
        initial_block_state,
        Block::AIR,
        world.uuid(),
        block_position,
    );

    assert_eq!(
        world.block_state_for_placement(&placement, true),
        expected_block_state
    );
}

#[test]
fn prepared_placement_does_not_apply_the_rule_a_second_time() {
    let mut world = World::new_with_dimension_name(
        uuid::Uuid::new_v4(),
        spinel_registry::dimension_type::DimensionType::OVERWORLD,
        Identifier::minecraft("overworld"),
    );
    let block_position = BlockPosition::new(1, 64, 1);
    let initial_block_state = Block::OAK_LOG.default_state();
    let expected_block_state = initial_block_state.with_property("axis", "z").unwrap();
    world.load_chunk(block_position.into()).unwrap();
    world.register_block_placement_rule(OakLogAxisTransitionRule);
    let placement = BlockHandlerPlacement::new(
        initial_block_state,
        Block::AIR,
        world.uuid(),
        block_position,
    );
    let placed_block_state = world.block_state_for_placement(&placement, true);
    let prepared_placement =
        BlockHandlerPlacement::new(placed_block_state, Block::AIR, world.uuid(), block_position)
            .set_placement_rule_was_applied(true);

    assert!(world.place_block_with_updates(prepared_placement, true));
    assert_eq!(
        world.loaded_block_state_at(block_position),
        Some(expected_block_state)
    );
}

#[test]
fn placement_state_exposes_minestom_context_and_preserves_item_stack() {
    let block_state = Block::OAK_LOG.default_state();
    let item_stack = ItemStack::of(Material::STONE);
    let player_position = EntityPosition::new(1.5, 64.0, 1.5, 90.0, 20.0);
    let placement_state = BlockPlacementState::new(
        None,
        block_state,
        Some(BlockFace::North),
        BlockPosition::new(1, 64, 1),
        Some((0.25, 0.5, 0.75)),
        Some(player_position),
        Some(item_stack.clone()),
        true,
    );

    assert_eq!(placement_state.block(), Block::OAK_LOG);
    assert_eq!(placement_state.block_state(), block_state);
    assert_eq!(placement_state.block_face(), Some(BlockFace::North));
    assert_eq!(
        placement_state.place_position(),
        BlockPosition::new(1, 64, 1)
    );
    assert_eq!(placement_state.cursor_position(), Some((0.25, 0.5, 0.75)));
    assert_eq!(placement_state.player_position(), Some(player_position));
    assert_eq!(placement_state.used_item_stack(), Some(item_stack));
    assert!(placement_state.player_is_shifting());
}
