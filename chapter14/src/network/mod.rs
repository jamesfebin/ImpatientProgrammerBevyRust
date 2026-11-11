mod connection;
mod players;

use bevy::prelude::*;

use crate::characters::spawn::PlayerSpawned;
use crate::map::seed::WorldSeed;
use crate::module_bindings::DbConnection;
use crate::state::{in_multiplayer, GameState};

use connection::{
    cleanup_network, connect_to_spacetimedb, despawn_multiplayer_screen, fetch_world_seed,
    handle_join_button, handle_join_button_hover, handle_multiplayer_back,
    process_spacetimedb_messages, spawn_multiplayer_screen, update_join_button,
    update_multiplayer_screen,
};
use players::{
    cleanup_remote_players, mark_in_world, mark_out_of_world, move_remote_players,
    send_position_to_server, spawn_local_multiplayer_player, sync_remote_players, LastSentPosition,
    PositionSyncTimer,
};

pub use connection::PendingWorldSeed;

#[derive(Resource)]
pub struct SpacetimeConnection {
    pub conn: DbConnection,
}

pub struct NetworkPlugin;

impl Plugin for NetworkPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PositionSyncTimer>()
            .init_resource::<LastSentPosition>()
            .add_systems(
                OnEnter(GameState::Loading),
                // Only connect / show the Join screen on the FIRST entry to multiplayer.
                // On a death-restart the connection (and the world seed) persist, so we
                // skip reconnecting — reconnecting churns the subscription and drops our
                // view of other players.
                (connect_to_spacetimedb, spawn_multiplayer_screen)
                    .run_if(in_multiplayer)
                    .run_if(not(resource_exists::<SpacetimeConnection>)),
            )
            .add_systems(
                Update,
                (
                    process_spacetimedb_messages
                        .run_if(resource_exists::<SpacetimeConnection>),
                    fetch_world_seed
                        .run_if(in_state(GameState::Loading))
                        .run_if(resource_exists::<SpacetimeConnection>)
                        .run_if(not(resource_exists::<PendingWorldSeed>))
                        .run_if(not(resource_exists::<WorldSeed>)),
                    update_multiplayer_screen.run_if(in_state(GameState::Loading)),
                    update_join_button.run_if(in_state(GameState::Loading)),
                    handle_join_button.run_if(in_state(GameState::Loading)),
                    handle_join_button_hover.run_if(in_state(GameState::Loading)),
                    handle_multiplayer_back.run_if(in_state(GameState::Loading)),
                )
                    .run_if(in_multiplayer),
            )
            // In-world multiplayer systems (Milestones 5 & 6), run during play.
            .add_systems(
                Update,
                (
                    spawn_local_multiplayer_player
                        .run_if(resource_exists::<SpacetimeConnection>)
                        .run_if(resource_equals(PlayerSpawned(false))),
                    send_position_to_server.run_if(resource_exists::<SpacetimeConnection>),
                    sync_remote_players.run_if(resource_exists::<SpacetimeConnection>),
                    move_remote_players,
                )
                    .run_if(in_state(GameState::Playing))
                    .run_if(in_multiplayer),
            )
            // Tell the server we've entered / left the world so others render us
            // only after our map generation is done.
            .add_systems(
                OnEnter(GameState::Playing),
                mark_in_world
                    .run_if(in_multiplayer)
                    .run_if(resource_exists::<SpacetimeConnection>),
            )
            .add_systems(
                OnEnter(GameState::Loading),
                mark_out_of_world
                    .run_if(in_multiplayer)
                    .run_if(resource_exists::<SpacetimeConnection>),
            )
            .add_systems(
                OnExit(GameState::Loading),
                despawn_multiplayer_screen,
            )
            .add_systems(
                OnEnter(GameState::MainMenu),
                (
                    cleanup_remote_players,
                    cleanup_network.run_if(resource_exists::<SpacetimeConnection>),
                ),
            );
    }
}
