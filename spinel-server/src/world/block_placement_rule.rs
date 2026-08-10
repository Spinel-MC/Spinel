use crate::entity::EntityPosition;
use crate::events::player_block_interact::BlockFace;
use crate::world::{Block, BlockPosition, BlockState, WorldHandle};
use spinel_registry::{ItemStack, Material};
use std::collections::HashMap;
use std::sync::Arc;

pub const DEFAULT_BLOCK_UPDATE_RANGE: i32 = 10;

#[derive(Clone, Debug)]
pub struct BlockPlacementState {
    instance: Option<WorldHandle>,
    block_state: BlockState,
    block_face: Option<BlockFace>,
    place_position: BlockPosition,
    cursor_position: Option<(f32, f32, f32)>,
    player_position: Option<EntityPosition>,
    used_item_stack: Option<ItemStack>,
    player_is_shifting: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct BlockUpdateState {
    instance: Option<WorldHandle>,
    block_position: BlockPosition,
    current_block_state: BlockState,
    from_face: BlockFace,
}

#[derive(Clone, Debug)]
pub struct BlockReplacement {
    block: Block,
    block_face: BlockFace,
    cursor_position: (f32, f32, f32),
    is_offset: bool,
    material: Material,
}

pub trait BlockPlacementRule: Send + Sync {
    fn block(&self) -> Block;

    fn get_block(&self) -> Block {
        self.block()
    }

    fn block_place(&self, placement: BlockPlacementState) -> Option<BlockState>;

    fn block_update(&self, update: BlockUpdateState) -> BlockState {
        update.current_block_state()
    }

    fn is_self_replaceable(&self, _replacement: BlockReplacement) -> bool {
        false
    }

    fn max_update_distance(&self) -> i32 {
        DEFAULT_BLOCK_UPDATE_RANGE
    }
}

#[derive(Default)]
pub struct BlockPlacementRuleRegistry {
    rules: HashMap<Block, Arc<dyn BlockPlacementRule>>,
}

impl BlockPlacementRuleRegistry {
    pub fn register(&mut self, rule: impl BlockPlacementRule + 'static) {
        self.rules.insert(rule.get_block(), Arc::new(rule));
    }

    pub fn rule(&self, block: Block) -> Option<Arc<dyn BlockPlacementRule>> {
        self.rules.get(&block).cloned()
    }
}

impl BlockReplacement {
    pub const fn new(
        block: Block,
        block_face: BlockFace,
        cursor_position: (f32, f32, f32),
        is_offset: bool,
        material: Material,
    ) -> Self {
        Self {
            block,
            block_face,
            cursor_position,
            is_offset,
            material,
        }
    }

    pub const fn block(&self) -> Block {
        self.block
    }

    pub const fn block_face(&self) -> BlockFace {
        self.block_face
    }

    pub const fn cursor_position(&self) -> (f32, f32, f32) {
        self.cursor_position
    }

    pub const fn is_offset(&self) -> bool {
        self.is_offset
    }

    pub const fn material(&self) -> &Material {
        &self.material
    }
}

impl BlockPlacementState {
    pub fn new(
        instance: Option<WorldHandle>,
        block_state: BlockState,
        block_face: Option<BlockFace>,
        place_position: BlockPosition,
        cursor_position: Option<(f32, f32, f32)>,
        player_position: Option<EntityPosition>,
        used_item_stack: Option<ItemStack>,
        player_is_shifting: bool,
    ) -> Self {
        Self {
            instance,
            block_state,
            block_face,
            place_position,
            cursor_position,
            player_position,
            used_item_stack,
            player_is_shifting,
        }
    }

    pub const fn block(&self) -> Block {
        self.block_state.block()
    }

    pub const fn block_state(&self) -> BlockState {
        self.block_state
    }

    pub const fn block_face(&self) -> Option<BlockFace> {
        self.block_face
    }

    pub const fn instance(&self) -> Option<WorldHandle> {
        self.instance
    }

    pub const fn place_position(&self) -> BlockPosition {
        self.place_position
    }

    pub const fn cursor_position(&self) -> Option<(f32, f32, f32)> {
        self.cursor_position
    }

    pub const fn player_position(&self) -> Option<EntityPosition> {
        self.player_position
    }

    pub fn used_item_stack(&self) -> Option<ItemStack> {
        self.used_item_stack.clone()
    }

    pub const fn player_is_shifting(&self) -> bool {
        self.player_is_shifting
    }
}

impl BlockUpdateState {
    pub const fn new(
        instance: Option<WorldHandle>,
        block_position: BlockPosition,
        current_block_state: BlockState,
        from_face: BlockFace,
    ) -> Self {
        Self {
            instance,
            block_position,
            current_block_state,
            from_face,
        }
    }

    pub const fn instance(&self) -> Option<WorldHandle> {
        self.instance
    }

    pub const fn block_position(&self) -> BlockPosition {
        self.block_position
    }

    pub const fn current_block(&self) -> Block {
        self.current_block_state.block()
    }

    pub const fn current_block_state(&self) -> BlockState {
        self.current_block_state
    }

    pub const fn from_face(&self) -> BlockFace {
        self.from_face
    }
}
