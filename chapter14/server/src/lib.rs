use petname::Generator;
use spacetimedb::rand::RngCore;
use spacetimedb::{Identity, ReducerContext, Table};

// The client's world is centered on the origin (the collision map uses
// origin = -TILE_SIZE * TOTAL_GRID / 2), so map center is (0, 0) in the
// coordinates the client sends. New players start there; the client then
// picks a clear, non-overlapping spawn and streams its real position up.
const SPAWN_X: f32 = 0.0;
const SPAWN_Y: f32 = 0.0;
// Facing stored as u8 to match the client's Facing::direction_index()
// (Up = 0, Left = 1, Down = 2, Right = 3). New players face down.
const FACING_DOWN: u8 = 2;

#[spacetimedb::table(accessor = player, public)]
pub struct Player {
    #[primary_key]
    identity: Identity,
    #[unique]
    username: String,
    position_x: f32,
    position_y: f32,
    facing_direction: u8,
    is_online: bool,
    // True only once the player has finished generating the world and is actually
    // playing. Others render a player in their world only when this is true, so a
    // still-loading player can't be seen (and gain an advantage). The join-screen
    // name list keys off `is_online` instead, so names still show while connecting.
    in_game: bool,
}

#[spacetimedb::table(accessor = world_config, public)]
pub struct WorldConfig {
    #[primary_key]
    id: u32,
    map_seed: u64,
    world_width: u32,
    world_height: u32,
}

/// Generate a human-readable random name like "brave-purple-fox"
fn generate_username(ctx: &ReducerContext) -> String {
    let mut rng = ctx.rng();
    let petnames = petname::Petnames::default();
    petnames
        .generate(&mut rng, 3, "-")
        .unwrap_or_else(|| format!("player-{}", ctx.timestamp.to_micros_since_unix_epoch()))
}

#[spacetimedb::reducer(init)]
pub fn init(ctx: &ReducerContext) {
    let seed = ctx.rng().next_u64();
    ctx.db.world_config().insert(WorldConfig {
        id: 0,
        map_seed: seed,
        world_width: 10,
        world_height: 10,
    });
    log::info!("Server module initialized with world seed {}", seed);
}

#[spacetimedb::reducer(client_connected)]
pub fn identity_connected(ctx: &ReducerContext) {
    let sender = ctx.sender();
    if let Some(player) = ctx.db.player().identity().find(sender) {
        // Returning player — mark online, but not yet in the world (they re-enter
        // through the join screen and generation again).
        log::info!("Player '{}' reconnected", player.username);
        ctx.db.player().identity().update(Player {
            is_online: true,
            in_game: false,
            ..player
        });
    } else {
        // New player — create with generated name
        let username = generate_username(ctx);
        log::info!("New player '{}' joined", username);
        ctx.db.player().insert(Player {
            identity: sender,
            username,
            position_x: SPAWN_X,
            position_y: SPAWN_Y,
            facing_direction: FACING_DOWN,
            is_online: true,
            in_game: false,
        });
    }
}

#[spacetimedb::reducer(client_disconnected)]
pub fn identity_disconnected(ctx: &ReducerContext) {
    let sender = ctx.sender();
    if let Some(player) = ctx.db.player().identity().find(sender) {
        log::info!("Player '{}' disconnected", player.username);
        ctx.db.player().identity().update(Player {
            is_online: false,
            ..player
        });
    } else {
        log::warn!("Disconnect for unknown identity: {:?}", sender);
    }
}

#[spacetimedb::reducer]
pub fn register_player(ctx: &ReducerContext, username: String) -> Result<(), String> {
    if username.is_empty() {
        return Err("Username must not be empty".to_string());
    }
    if username.len() > 32 {
        return Err("Username must be 32 characters or less".to_string());
    }

    let sender = ctx.sender();

    if ctx.db.player().username().find(&username)
        .is_some_and(|p| p.identity != sender)
    {
        return Err(format!("'{}' is already taken", username));
    }

    if let Some(player) = ctx.db.player().identity().find(sender) {
        log::info!("Player '{}' renamed to '{}'", player.username, username);
        ctx.db.player().identity().update(Player {
            username,
            ..player
        });
        Ok(())
    } else {
        Err("Cannot rename: player not found. Connect first.".to_string())
    }
}

/// Store the caller's latest position and facing. Movement is client-authoritative:
/// the client computes its own position (with local collision) and reports it here;
/// the server only checks the player exists and is online, then broadcasts it to
/// everyone via the `player` table subscription.
#[spacetimedb::reducer]
pub fn update_player_position(
    ctx: &ReducerContext,
    x: f32,
    y: f32,
    facing_direction: u8,
) -> Result<(), String> {
    let sender = ctx.sender();

    let Some(player) = ctx.db.player().identity().find(sender) else {
        return Err("Player not found".to_string());
    };

    if !player.is_online {
        return Err("Player is offline".to_string());
    }

    ctx.db.player().identity().update(Player {
        position_x: x,
        position_y: y,
        facing_direction,
        ..player
    });

    Ok(())
}

/// Mark whether the caller is actively in the world. The client sets this to
/// `true` once its map generation finishes and it enters the Playing state, and
/// back to `false` while it is (re)generating. Other clients only render a player
/// whose `in_game` is true.
#[spacetimedb::reducer]
pub fn set_in_game(ctx: &ReducerContext, value: bool) -> Result<(), String> {
    let sender = ctx.sender();

    let Some(player) = ctx.db.player().identity().find(sender) else {
        return Err("Player not found".to_string());
    };

    ctx.db.player().identity().update(Player {
        in_game: value,
        ..player
    });

    Ok(())
}
