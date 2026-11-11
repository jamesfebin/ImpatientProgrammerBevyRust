// src/network/players.rs

use bevy::prelude::*;

use crate::characters::facing::Facing;
use crate::characters::input::Player;
use crate::module_bindings::update_player_position_reducer::update_player_position;

use super::SpacetimeConnection;

/// Fires 20 times a second to throttle how often we send our position.
#[derive(Resource)]
pub struct PositionSyncTimer(pub Timer);

impl Default for PositionSyncTimer {
    fn default() -> Self {
        Self(Timer::from_seconds(0.05, TimerMode::Repeating))
    }
}

/// The last position we sent, so we can skip sub-pixel updates.
#[derive(Resource, Default)]
pub struct LastSentPosition(pub Option<Vec2>);

/// Every 50ms, push the local player's position + facing to the server.
pub fn send_position_to_server(
    time: Res<Time>,
    mut timer: ResMut<PositionSyncTimer>,
    mut last_sent: ResMut<LastSentPosition>,
    connection: Res<SpacetimeConnection>,
    query: Query<(&Transform, &Facing), With<Player>>,
) {
    timer.0.tick(time.delta());
    if !timer.0.just_finished() {
        return;
    }

    let Ok((transform, facing)) = query.single() else {
        return; // player not spawned yet
    };
    let pos = transform.translation.truncate();

    // If we've barely moved since the last send, don't bother.
    if let Some(last) = last_sent.0 {
        if last.distance(pos) < 1.0 {
            return;
        }
    }

    if connection
        .conn
        .reducers
        .update_player_position(pos.x, pos.y, facing.to_u8())
        .is_ok()
    {
        last_sent.0 = Some(pos);
    }
}
use spacetimedb_sdk::DbContext;

use crate::characters::config::CharactersList;
use crate::characters::spawn::{
    spawn_player_entity, CharactersListResource, CurrentCharacterIndex, PlayerSpawned,
};
use crate::collision::CollisionMap;
use crate::config::player::COLLIDER_RADIUS;
use crate::module_bindings::player_table::PlayerTableAccess;

const SPAWN_SEPARATION: f32 = COLLIDER_RADIUS * 3.0;

pub fn spawn_local_multiplayer_player(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut atlas_layouts: ResMut<Assets<TextureAtlasLayout>>,
    characters_lists: Res<Assets<CharactersList>>,
    characters_list_res: Option<Res<CharactersListResource>>,
    character_index: Res<CurrentCharacterIndex>,
    collision_map: Option<Res<CollisionMap>>,
    connection: Res<SpacetimeConnection>,
    mut player_spawned: ResMut<PlayerSpawned>,
) {
    // Wait for the map, character list, our identity, and our own row.
    let Some(collision_map) = collision_map else { return };
    let Some(characters_list_res) = characters_list_res else { return };
    let Some(characters_list) = characters_lists.get(&characters_list_res.handle) else { return };
    let Some(local_identity) = connection.conn.try_identity() else { return };
    let Some(me) = connection.conn.db.player().identity().find(&local_identity) else { return };

    let character_entry = &characters_list.characters[character_index.index];

    // Desired spot: our stored position. (0,0) for a new player, last position for a returning one.
    let desired = Vec2::new(me.position_x, me.position_y);

    // Every other online player's position, so we don't drop onto them.
    let occupied: Vec<Vec2> = connection
        .conn
        .db
        .player()
        .iter()
        .filter(|p| p.is_online && p.identity != local_identity)
        .map(|p| Vec2::new(p.position_x, p.position_y))
        .collect();

    let spawn_pos = collision_map
        .find_clear_position_avoiding(desired, COLLIDER_RADIUS, &occupied, SPAWN_SEPARATION)
        .or_else(|| collision_map.find_nearest_clear_position(desired, COLLIDER_RADIUS))
        .unwrap_or(desired);

    spawn_player_entity(&mut commands, &asset_server, &mut atlas_layouts, character_entry, spawn_pos);
    player_spawned.0 = true;
    info!("Multiplayer player spawned at {:?}", spawn_pos);
}
use std::collections::{HashMap, HashSet};

use spacetimedb_sdk::{Identity, Table};

use crate::characters::animation::{AnimationController, AnimationTimer, DEFAULT_ANIMATION_FRAME_TIME};
use crate::characters::spawn::build_character_sprite;
use crate::characters::state::CharacterState;
use crate::config::player::{PLAYER_SCALE, PLAYER_Z_POSITION};

#[derive(Component)]
pub struct RemotePlayer {
    pub identity: Identity,
    /// Latest server position; the entity glides toward this each frame.
    pub target: Vec2,
}

pub fn sync_remote_players(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut atlas_layouts: ResMut<Assets<TextureAtlasLayout>>,
    characters_lists: Res<Assets<CharactersList>>,
    characters_list_res: Option<Res<CharactersListResource>>,
    connection: Res<SpacetimeConnection>,
    mut query: Query<(Entity, &mut RemotePlayer, &mut Facing)>,
) {
    let Some(local_identity) = connection.conn.try_identity() else { return };
    let Some(characters_list_res) = characters_list_res else { return };
    let Some(characters_list) = characters_lists.get(&characters_list_res.handle) else { return };
    let Some(character_entry) = characters_list.characters.first() else { return };

    // Who should be visible right now: online players that aren't us.
    let mut desired: HashMap<Identity, (String, Vec2, u8)> = HashMap::new();
    for p in connection.conn.db.player().iter() {
        if p.is_online && p.in_game && p.identity != local_identity {
            desired.insert(
                p.identity,
                (p.username.clone(), Vec2::new(p.position_x, p.position_y), p.facing_direction),
            );
        }
    }

    // Update the entities that still exist; despawn ones that left.
    let mut present: HashSet<Identity> = HashSet::new();
    for (entity, mut remote, mut facing) in query.iter_mut() {
        match desired.get(&remote.identity) {
            Some((_, pos, face)) => {
                remote.target = *pos;
                *facing = Facing::from_u8(*face);
                present.insert(remote.identity);
            }
            None => {
                commands.entity(entity).despawn();
            }
        }
    }

    // Spawn players we're seeing for the first time.
    for (identity, (username, pos, face)) in desired.iter() {
        if present.contains(identity) {
            continue;
        }
        let sprite = build_character_sprite(&asset_server, &mut atlas_layouts, character_entry);
        commands.spawn((
            RemotePlayer { identity: *identity, target: *pos },
            Transform::from_translation(pos.extend(PLAYER_Z_POSITION))
                .with_scale(Vec3::splat(PLAYER_SCALE)),
            sprite,
            AnimationController::default(),
            CharacterState::default(),
            Facing::from_u8(*face),
            AnimationTimer(Timer::from_seconds(DEFAULT_ANIMATION_FRAME_TIME, TimerMode::Repeating)),
            character_entry.clone(),
            Name::new(username.clone()),
        ));
        info!("Remote player joined: {}", username);
    }
}

pub fn move_remote_players(
    time: Res<Time>,
    mut query: Query<(&RemotePlayer, &mut Transform, &mut CharacterState)>,
) {
    let lerp_factor = (12.0 * time.delta_secs()).min(1.0);

    for (remote, mut transform, mut state) in query.iter_mut() {
        let current = transform.translation.truncate();
        let dist = current.distance(remote.target);

        let next = current.lerp(remote.target, lerp_factor);
        transform.translation.x = next.x;
        transform.translation.y = next.y;

        let desired_state = if dist > 2.0 {
            CharacterState::Walking
        } else {
            CharacterState::Idle
        };
        if *state != desired_state {
            *state = desired_state; // triggers the animation change
        }
    }
}

pub fn cleanup_remote_players(
    mut commands: Commands,
    remotes: Query<Entity, With<RemotePlayer>>,
    mut last_sent: ResMut<LastSentPosition>,
    mut timer: ResMut<PositionSyncTimer>,
) {
    for entity in remotes.iter() {
        commands.entity(entity).despawn();
    }
    last_sent.0 = None;
    timer.0.reset();
}

use crate::module_bindings::leave_world_reducer::leave_world;

pub fn mark_out_of_world(
    connection: Res<SpacetimeConnection>,
    mut last_sent: ResMut<LastSentPosition>,
    mut timer: ResMut<PositionSyncTimer>,
) {
    let _ = connection.conn.reducers.leave_world();
    last_sent.0 = None;
    timer.0.reset();
}
