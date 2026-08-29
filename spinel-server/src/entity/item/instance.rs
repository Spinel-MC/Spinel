use crate::entity::item::metadata::ItemEntityMeta;
use crate::entity::metadata::definitions;
use crate::entity::physics::{EntityMovement, EntityMovementPacket, simulate_vanilla_collision};
use crate::entity::{EntityPosition, EntitySynchronizationMode, GenericEntity};
use crate::world::{BlockPosition, ChunkPosition, WorldSnapshot};
use rand::Rng;
use spinel_core::network::clientbound::play::entity_position::EntityPositionPacket;
use spinel_core::network::clientbound::play::spawn_entity::SpawnEntityPacket;
use spinel_network::types::entity_metadata::MetadataValue;
use spinel_network::types::{Slot, Vector3d, Velocity};
use spinel_registry::{BlockShapeBox, EntityType, ItemStack};
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use uuid::Uuid;

const NO_MERGE_DELAY: u64 = u64::MAX;
const SERVER_TICKS_PER_SECOND: f64 = 20.0;
const SERVER_TICK_MILLIS: u64 = 50;
const VANILLA_ITEM_GRAVITY: f64 = 0.04;
const VANILLA_ITEM_HORIZONTAL_RESISTANCE: f64 = 0.9800000190734863;
const VANILLA_ITEM_VERTICAL_RESISTANCE: f64 = 0.98;
const VANILLA_ITEM_GROUND_BOUNCE: f64 = -0.5;
const VANILLA_ITEM_STATIONARY_HORIZONTAL_DISTANCE_SQUARED: f64 = 0.00001;
const VANILLA_ITEM_COLLISION_DEFLATION: f64 = 0.0000001;
const VANILLA_ITEM_STUCK_PUSH_DAMPING: f64 = 0.75;
const VANILLA_ITEM_STUCK_PUSH_RANDOM_SPEED_RANGE: f64 = 0.2;
const VANILLA_ITEM_STUCK_PUSH_BASE_SPEED: f64 = 0.1;
const VANILLA_MOVING_MERGE_INTERVAL_TICKS: u64 = 2;
const VANILLA_STATIONARY_MERGE_INTERVAL_TICKS: u64 = 40;
const VANILLA_ITEM_LIFETIME_TICKS: u64 = 6000;
static MERGE_DELAY_TICKS: AtomicU64 = AtomicU64::new(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemEntityPhysics {
    GenericPhysics,
    VanillaPhysics,
}

#[derive(Clone, Copy)]
enum ItemStuckPushDirection {
    North,
    South,
    West,
    East,
    Up,
}

#[derive(Clone, Copy)]
struct ItemStuckPushCandidate {
    direction: ItemStuckPushDirection,
    distance: f64,
}

pub struct ItemEntity {
    entity: GenericEntity,
    item_stack: ItemStack,
    is_pickable: bool,
    is_mergeable: bool,
    merge_range: f32,
    spawned_at: Instant,
    pickup_delay: Duration,
    last_merge_check_tick: u64,
    previous_on_ground: bool,
    physics: ItemEntityPhysics,
    vanilla_velocity_per_tick: Option<Vector3d>,
    vanilla_initial_movement_pending: bool,
    vanilla_initial_movement_on_ground: bool,
    target: Option<Uuid>,
}

impl ItemEntity {
    pub fn new(item_stack: ItemStack) -> Self {
        Self::with_uuid(item_stack, Uuid::new_v4())
    }

    pub fn with_uuid(item_stack: ItemStack, uuid: Uuid) -> Self {
        let mut item_entity = Self {
            entity: GenericEntity::with_uuid(EntityType::ITEM, uuid),
            item_stack: ItemStack::air(),
            is_pickable: true,
            is_mergeable: true,
            merge_range: 1.0,
            spawned_at: Instant::now(),
            pickup_delay: Duration::ZERO,
            last_merge_check_tick: 0,
            previous_on_ground: false,
            physics: ItemEntityPhysics::GenericPhysics,
            vanilla_velocity_per_tick: None,
            vanilla_initial_movement_pending: false,
            vanilla_initial_movement_on_ground: false,
            target: None,
        };
        item_entity.set_bounding_box_dimensions(0.25, 0.25, 0.25);
        item_entity.set_item_metadata(item_stack);
        item_entity
    }

    pub fn get_item_stack(&self) -> &ItemStack {
        &self.item_stack
    }

    pub fn get_entity_meta_mut(&mut self) -> ItemEntityMeta<'_> {
        ItemEntityMeta::new(self)
    }

    pub(crate) fn set_item_metadata(&mut self, item_stack: ItemStack) {
        self.entity.get_metadata_mut().set(
            &definitions::get_item_stack(),
            MetadataValue::Slot(Slot::from_item_stack(&item_stack)),
        );
        self.item_stack = item_stack;
    }

    pub fn spawn_packet(&self) -> SpawnEntityPacket {
        let mut packet = self.entity.spawn_packet();
        packet.data = 0;
        packet.velocity = self.entity.get_protocol_velocity();
        packet
    }

    pub(crate) fn movement_before_tick(&mut self) -> Option<EntityMovement> {
        if let Some(initial_movement) = self.take_initial_vanilla_movement() {
            return Some(initial_movement);
        }
        if self.physics != ItemEntityPhysics::VanillaPhysics {
            return None;
        }
        self.entity.position_movement_before_tick()
    }

    pub(crate) fn movement_tick(&mut self, world: &WorldSnapshot) -> Option<EntityMovement> {
        let movement = match self.physics {
            ItemEntityPhysics::GenericPhysics => {
                let movement = self.entity.movement_tick(world);
                let has_landed = !self.previous_on_ground && self.entity.is_on_ground();
                if has_landed {
                    self.entity.synchronize_next_tick();
                }
                movement
            }
            ItemEntityPhysics::VanillaPhysics => self.vanilla_movement_tick(world),
        };
        self.previous_on_ground = self.entity.is_on_ground();
        movement
    }

    fn vanilla_movement_tick(&mut self, world: &WorldSnapshot) -> Option<EntityMovement> {
        if self.get_vehicle().is_some() {
            return None;
        }
        let position_before_movement = self.get_position();
        let mut velocity_per_tick = vanilla_item_velocity_per_tick(self);
        if let Some(stuck_push_velocity_per_tick) =
            self.vanilla_stuck_push_velocity_per_tick(world, velocity_per_tick)
        {
            velocity_per_tick = stuck_push_velocity_per_tick;
            self.set_vanilla_velocity_per_tick(velocity_per_tick);
        }
        if !self.should_vanilla_item_move_this_tick(velocity_per_tick) {
            self.set_vanilla_velocity_per_tick(velocity_per_tick);
            return self.take_initial_vanilla_movement();
        }
        let collision = simulate_vanilla_collision(
            position_before_movement,
            Velocity(velocity_per_tick),
            self.get_bounding_box(),
            world,
            None,
        );
        let position_after_movement = collision.get_new_position();
        if !world.is_chunk_loaded(ChunkPosition::from(position_after_movement)) {
            return None;
        }
        let horizontal_resistance = vanilla_item_horizontal_resistance(
            world,
            position_after_movement,
            collision.is_on_ground(),
        );
        let moved_velocity_per_tick = collision.get_new_velocity_per_tick().0;
        let next_velocity_per_tick = Vector3d {
            x: moved_velocity_per_tick.x * horizontal_resistance,
            y: match collision.is_on_ground() && moved_velocity_per_tick.y < 0.0 {
                true => {
                    moved_velocity_per_tick.y
                        * VANILLA_ITEM_VERTICAL_RESISTANCE
                        * VANILLA_ITEM_GROUND_BOUNCE
                }
                false => moved_velocity_per_tick.y * VANILLA_ITEM_VERTICAL_RESISTANCE,
            },
            z: moved_velocity_per_tick.z * horizontal_resistance,
        };
        self.set_vanilla_velocity_per_tick(next_velocity_per_tick);
        self.set_on_ground(collision.is_on_ground());
        if position_before_movement == position_after_movement {
            return self.take_initial_vanilla_movement();
        }
        self.set_position(position_after_movement);
        let has_landed = !self.previous_on_ground && self.entity.is_on_ground();
        if has_landed {
            self.entity.synchronize_next_tick();
        }
        self.take_initial_vanilla_movement()
    }

    pub fn is_pickable(&self) -> bool {
        self.is_pickable && self.spawned_at.elapsed() >= self.pickup_delay
    }

    pub fn set_pickable(&mut self, is_pickable: bool) {
        self.is_pickable = is_pickable;
    }

    pub const fn has_pickup_enabled(&self) -> bool {
        self.is_pickable
    }

    pub const fn is_mergeable(&self) -> bool {
        self.is_mergeable
    }

    pub fn set_mergeable(&mut self, is_mergeable: bool) {
        self.is_mergeable = is_mergeable;
    }

    pub const fn get_merge_range(&self) -> f32 {
        self.merge_range
    }

    pub fn set_merge_range(&mut self, merge_range: f32) {
        self.merge_range = merge_range;
    }

    pub const fn get_pickup_delay(&self) -> Duration {
        self.pickup_delay
    }

    pub fn set_pickup_delay(&mut self, pickup_delay: Duration) {
        self.pickup_delay = pickup_delay;
    }

    pub const fn get_physics(&self) -> ItemEntityPhysics {
        self.physics
    }

    pub fn set_physics(&mut self, physics: ItemEntityPhysics) {
        self.physics = physics;
        self.vanilla_velocity_per_tick = None;
    }

    pub fn set_synchronization_mode(&mut self, synchronization_mode: EntitySynchronizationMode) {
        let was_vanilla_synchronization = self.entity.get_synchronization_mode()
            == EntitySynchronizationMode::VanillaSynchronization;
        self.entity.set_synchronization_mode(synchronization_mode);
        if synchronization_mode == EntitySynchronizationMode::VanillaSynchronization
            && !was_vanilla_synchronization
        {
            self.vanilla_initial_movement_pending = true;
            self.vanilla_initial_movement_on_ground = self.entity.is_on_ground();
            return;
        }
        if synchronization_mode != EntitySynchronizationMode::VanillaSynchronization {
            self.vanilla_initial_movement_pending = false;
        }
    }

    pub fn synchronize_next_tick(&mut self) {
        self.vanilla_initial_movement_pending = false;
        self.entity.synchronize_next_tick();
    }

    pub(crate) fn set_velocity(&mut self, velocity: Velocity) {
        self.vanilla_velocity_per_tick = None;
        self.entity.set_velocity(velocity);
    }

    pub const fn get_target(&self) -> Option<Uuid> {
        self.target
    }

    pub fn set_target(&mut self, target: Option<Uuid>) {
        self.target = target;
    }

    pub fn get_time_since_spawn(&self) -> Duration {
        self.spawned_at.elapsed()
    }

    pub fn get_merge_delay() -> Option<Duration> {
        let merge_delay_ticks = MERGE_DELAY_TICKS.load(Ordering::Relaxed);
        (merge_delay_ticks != NO_MERGE_DELAY)
            .then(|| Duration::from_millis(merge_delay_ticks.saturating_mul(SERVER_TICK_MILLIS)))
    }

    pub fn set_merge_delay(merge_delay: Option<Duration>) {
        let merge_delay_ticks = merge_delay.map_or(NO_MERGE_DELAY, |merge_delay| {
            let merge_delay_millis = u64::try_from(merge_delay.as_millis()).unwrap_or(u64::MAX);
            merge_delay_millis.div_ceil(SERVER_TICK_MILLIS)
        });
        MERGE_DELAY_TICKS.store(merge_delay_ticks, Ordering::Relaxed);
    }

    pub(crate) fn should_check_merge(&mut self, current_tick: u64) -> bool {
        if self.physics == ItemEntityPhysics::VanillaPhysics {
            return self.should_check_vanilla_merge();
        }
        if !self.is_mergeable() || !self.is_pickable() {
            return false;
        }
        let merge_delay_ticks = MERGE_DELAY_TICKS.load(Ordering::Relaxed);
        if merge_delay_ticks != NO_MERGE_DELAY
            && current_tick.saturating_sub(self.last_merge_check_tick) < merge_delay_ticks
        {
            return false;
        }
        self.last_merge_check_tick = current_tick;
        true
    }

    fn should_check_vanilla_merge(&self) -> bool {
        if !self.is_vanilla_mergeable() {
            return false;
        }
        let merge_interval_ticks = match self.moved_between_block_positions() {
            true => VANILLA_MOVING_MERGE_INTERVAL_TICKS,
            false => VANILLA_STATIONARY_MERGE_INTERVAL_TICKS,
        };
        self.ticks() % merge_interval_ticks == 0
    }

    pub fn is_vanilla_mergeable(&self) -> bool {
        self.has_pickup_enabled()
            && self.is_mergeable()
            && self.ticks() < VANILLA_ITEM_LIFETIME_TICKS
            && self.item_stack.amount() < self.item_stack.max_stack_size()
    }

    fn moved_between_block_positions(&self) -> bool {
        let position = self.get_position();
        let previous_position = self.get_previous_position();
        position.get_x().floor() != previous_position.get_x().floor()
            || position.get_y().floor() != previous_position.get_y().floor()
            || position.get_z().floor() != previous_position.get_z().floor()
    }

    fn should_vanilla_item_move_this_tick(&self, velocity_per_tick: Vector3d) -> bool {
        if !self.is_on_ground() {
            return true;
        }
        if horizontal_distance_squared(velocity_per_tick)
            > VANILLA_ITEM_STATIONARY_HORIZONTAL_DISTANCE_SQUARED
        {
            return true;
        }
        let entity_id = u64::try_from(self.get_entity_id().get_value()).unwrap_or(0);
        (self.ticks() + entity_id) % 4 == 0
    }

    fn vanilla_stuck_push_velocity_per_tick(
        &self,
        world: &WorldSnapshot,
        velocity_per_tick: Vector3d,
    ) -> Option<Vector3d> {
        if !self.is_stuck_in_block_for_vanilla_item_physics(world) {
            return None;
        }
        let position = self.get_position();
        let bounding_box = self.get_bounding_box();
        let center_y =
            position.get_y() + (bounding_box.minimum_y() + bounding_box.maximum_y()) / 2.0;
        let push_direction =
            vanilla_item_stuck_push_direction(world, position.get_x(), center_y, position.get_z());
        Some(vanilla_item_stuck_push_velocity(
            push_direction,
            velocity_per_tick,
        ))
    }

    fn is_stuck_in_block_for_vanilla_item_physics(&self, world: &WorldSnapshot) -> bool {
        let position = self.get_position();
        let bounding_box = self.get_bounding_box().inflate(
            -VANILLA_ITEM_COLLISION_DEFLATION,
            -VANILLA_ITEM_COLLISION_DEFLATION,
            -VANILLA_ITEM_COLLISION_DEFLATION,
        );
        let entity_minimum = Vector3d {
            x: position.get_x() + bounding_box.minimum_x(),
            y: position.get_y() + bounding_box.minimum_y(),
            z: position.get_z() + bounding_box.minimum_z(),
        };
        let entity_maximum = Vector3d {
            x: position.get_x() + bounding_box.maximum_x(),
            y: position.get_y() + bounding_box.maximum_y(),
            z: position.get_z() + bounding_box.maximum_z(),
        };
        let minimum_block = BlockPosition::new(
            entity_minimum.x.floor() as i32,
            entity_minimum.y.floor() as i32,
            entity_minimum.z.floor() as i32,
        );
        let maximum_block = BlockPosition::new(
            entity_maximum.x.floor() as i32,
            entity_maximum.y.floor() as i32,
            entity_maximum.z.floor() as i32,
        );

        (minimum_block.x..=maximum_block.x).any(|block_x| {
            (minimum_block.y..=maximum_block.y).any(|block_y| {
                (minimum_block.z..=maximum_block.z).any(|block_z| {
                    let block_position = BlockPosition::new(block_x, block_y, block_z);
                    world
                        .block_state(block_position)
                        .collision_shape()
                        .iter()
                        .any(|shape| {
                            entity_box_intersects_shape(
                                entity_minimum,
                                entity_maximum,
                                block_position,
                                shape,
                            )
                        })
                })
            })
        })
    }

    pub fn spawn(&mut self) {
        self.spawned_at = Instant::now();
    }

    pub(crate) fn take_initial_vanilla_movement(&mut self) -> Option<EntityMovement> {
        if !self.vanilla_initial_movement_pending {
            return None;
        }
        self.vanilla_initial_movement_pending = false;
        Some(EntityMovement::new(
            self.get_entity_id(),
            self.get_position(),
            Some(EntityMovementPacket::Position(EntityPositionPacket {
                entity_id: self.get_entity_id().get_value(),
                delta_x: 0,
                delta_y: 0,
                delta_z: 0,
                on_ground: self.vanilla_initial_movement_on_ground,
            })),
            None,
            None,
        ))
    }
}

impl Deref for ItemEntity {
    type Target = GenericEntity;

    fn deref(&self) -> &Self::Target {
        &self.entity
    }
}

impl DerefMut for ItemEntity {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.entity
    }
}

fn vanilla_item_velocity_per_tick(item_entity: &ItemEntity) -> Vector3d {
    let stored_velocity_per_tick = match item_entity.vanilla_velocity_per_tick {
        Some(velocity_per_tick) => velocity_per_tick,
        None => {
            let velocity = item_entity.get_velocity().0;
            Vector3d {
                x: velocity.x / SERVER_TICKS_PER_SECOND,
                y: velocity.y / SERVER_TICKS_PER_SECOND,
                z: velocity.z / SERVER_TICKS_PER_SECOND,
            }
        }
    };
    Vector3d {
        x: stored_velocity_per_tick.x,
        y: if item_entity.has_no_gravity() {
            stored_velocity_per_tick.y
        } else {
            stored_velocity_per_tick.y - VANILLA_ITEM_GRAVITY
        },
        z: stored_velocity_per_tick.z,
    }
}

impl ItemEntity {
    fn set_vanilla_velocity_per_tick(&mut self, velocity_per_tick: Vector3d) {
        self.vanilla_velocity_per_tick = Some(velocity_per_tick);
        self.entity.set_velocity(Velocity(Vector3d {
            x: velocity_per_tick.x * SERVER_TICKS_PER_SECOND,
            y: velocity_per_tick.y * SERVER_TICKS_PER_SECOND,
            z: velocity_per_tick.z * SERVER_TICKS_PER_SECOND,
        }));
    }
}

fn horizontal_distance_squared(velocity: Vector3d) -> f64 {
    velocity.x * velocity.x + velocity.z * velocity.z
}

fn entity_box_intersects_shape(
    entity_minimum: Vector3d,
    entity_maximum: Vector3d,
    block_position: BlockPosition,
    shape: &BlockShapeBox,
) -> bool {
    let shape_minimum = Vector3d {
        x: f64::from(block_position.x) + shape.min_x,
        y: f64::from(block_position.y) + shape.min_y,
        z: f64::from(block_position.z) + shape.min_z,
    };
    let shape_maximum = Vector3d {
        x: f64::from(block_position.x) + shape.max_x,
        y: f64::from(block_position.y) + shape.max_y,
        z: f64::from(block_position.z) + shape.max_z,
    };
    entity_minimum.x < shape_maximum.x
        && entity_maximum.x > shape_minimum.x
        && entity_minimum.y < shape_maximum.y
        && entity_maximum.y > shape_minimum.y
        && entity_minimum.z < shape_maximum.z
        && entity_maximum.z > shape_minimum.z
}

fn vanilla_item_stuck_push_direction(
    world: &WorldSnapshot,
    x: f64,
    y: f64,
    z: f64,
) -> ItemStuckPushDirection {
    let block_position = BlockPosition::new(x.floor() as i32, y.floor() as i32, z.floor() as i32);
    let local_position = Vector3d {
        x: x - f64::from(block_position.x),
        y: y - f64::from(block_position.y),
        z: z - f64::from(block_position.z),
    };
    [
        ItemStuckPushCandidate {
            direction: ItemStuckPushDirection::North,
            distance: local_position.z,
        },
        ItemStuckPushCandidate {
            direction: ItemStuckPushDirection::South,
            distance: 1.0 - local_position.z,
        },
        ItemStuckPushCandidate {
            direction: ItemStuckPushDirection::West,
            distance: local_position.x,
        },
        ItemStuckPushCandidate {
            direction: ItemStuckPushDirection::East,
            distance: 1.0 - local_position.x,
        },
        ItemStuckPushCandidate {
            direction: ItemStuckPushDirection::Up,
            distance: 1.0 - local_position.y,
        },
    ]
    .into_iter()
    .filter(|candidate| {
        let offset_position = vanilla_item_stuck_push_offset(block_position, candidate.direction);
        !vanilla_item_block_has_full_collision_shape(world, offset_position)
    })
    .min_by(|left, right| left.distance.total_cmp(&right.distance))
    .map_or(ItemStuckPushDirection::Up, |candidate| candidate.direction)
}

fn vanilla_item_stuck_push_offset(
    block_position: BlockPosition,
    direction: ItemStuckPushDirection,
) -> BlockPosition {
    match direction {
        ItemStuckPushDirection::North => {
            BlockPosition::new(block_position.x, block_position.y, block_position.z - 1)
        }
        ItemStuckPushDirection::South => {
            BlockPosition::new(block_position.x, block_position.y, block_position.z + 1)
        }
        ItemStuckPushDirection::West => {
            BlockPosition::new(block_position.x - 1, block_position.y, block_position.z)
        }
        ItemStuckPushDirection::East => {
            BlockPosition::new(block_position.x + 1, block_position.y, block_position.z)
        }
        ItemStuckPushDirection::Up => {
            BlockPosition::new(block_position.x, block_position.y + 1, block_position.z)
        }
    }
}

fn vanilla_item_block_has_full_collision_shape(
    world: &WorldSnapshot,
    block_position: BlockPosition,
) -> bool {
    let collision_shape = world.block_state(block_position).collision_shape();
    collision_shape.len() == 1
        && collision_shape[0].min_x == 0.0
        && collision_shape[0].min_y == 0.0
        && collision_shape[0].min_z == 0.0
        && collision_shape[0].max_x == 1.0
        && collision_shape[0].max_y == 1.0
        && collision_shape[0].max_z == 1.0
}

fn vanilla_item_stuck_push_velocity(
    direction: ItemStuckPushDirection,
    velocity_per_tick: Vector3d,
) -> Vector3d {
    let push_speed = rand::rng().random_range(0.0..VANILLA_ITEM_STUCK_PUSH_RANDOM_SPEED_RANGE)
        + VANILLA_ITEM_STUCK_PUSH_BASE_SPEED;
    let damped_velocity = Vector3d {
        x: velocity_per_tick.x * VANILLA_ITEM_STUCK_PUSH_DAMPING,
        y: velocity_per_tick.y * VANILLA_ITEM_STUCK_PUSH_DAMPING,
        z: velocity_per_tick.z * VANILLA_ITEM_STUCK_PUSH_DAMPING,
    };
    match direction {
        ItemStuckPushDirection::North => Vector3d {
            z: -push_speed,
            ..damped_velocity
        },
        ItemStuckPushDirection::South => Vector3d {
            z: push_speed,
            ..damped_velocity
        },
        ItemStuckPushDirection::West => Vector3d {
            x: -push_speed,
            ..damped_velocity
        },
        ItemStuckPushDirection::East => Vector3d {
            x: push_speed,
            ..damped_velocity
        },
        ItemStuckPushDirection::Up => Vector3d {
            y: push_speed,
            ..damped_velocity
        },
    }
}

fn vanilla_item_horizontal_resistance(
    world: &WorldSnapshot,
    position: EntityPosition,
    is_on_ground: bool,
) -> f64 {
    if !is_on_ground {
        return VANILLA_ITEM_HORIZONTAL_RESISTANCE;
    }
    f64::from(world.block(vanilla_item_block_below(position)).friction() * 0.98)
}

fn vanilla_item_block_below(position: EntityPosition) -> BlockPosition {
    BlockPosition::new(
        position.get_x().floor() as i32,
        (position.get_y() - 0.999999).floor() as i32,
        position.get_z().floor() as i32,
    )
}
