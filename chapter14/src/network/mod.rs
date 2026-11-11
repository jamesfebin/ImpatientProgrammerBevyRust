mod connection;
mod players;

use bevy::prelude::*;

use crate::module_bindings::DbConnection;
use crate::characters::spawn::PlayerSpawned;
use crate::state::{GameState, in_multiplayer};

use connection::{
    cleanup_network, connect_to_spacetimedb, despawn_multiplayer_screen, fetch_world_seed,
    handle_join_button, handle_join_button_hover, handle_multiplayer_back,
    process_spacetimedb_messages, spawn_multiplayer_screen, update_join_button,
    update_multiplayer_screen,
};

pub use connection::PendingWorldSeed;

use players::{
    cleanup_remote_players, mark_out_of_world, move_remote_players,
    send_position_to_server, spawn_local_multiplayer_player, sync_remote_players, LastSentPosition,
    PositionSyncTimer,
};

#[derive(Resource)]
pub struct SpacetimeConnection {
    pub conn: DbConnection,
}

pub struct NetworkPlugin;

impl Plugin for NetworkPlugin {
    fn build(&self, app: &mut App) {
        app
            .init_resource::<PositionSyncTimer>()
            .init_resource::<LastSentPosition>()
            .add_systems(
            OnEnter(GameState::Loading),
            (connect_to_spacetimedb, spawn_multiplayer_screen)
                .run_if(in_multiplayer)
                .run_if(not(resource_exists::<SpacetimeConnection>)), // keep the live connection on restart
        )
        .add_systems(
            Update,
            (
                process_spacetimedb_messages.run_if(resource_exists::<SpacetimeConnection>),
                fetch_world_seed
                    .run_if(in_state(GameState::Loading))
                    .run_if(resource_exists::<SpacetimeConnection>)
                    .run_if(not(resource_exists::<PendingWorldSeed>)),
                update_multiplayer_screen.run_if(in_state(GameState::Loading)),
                update_join_button.run_if(in_state(GameState::Loading)),
                handle_join_button.run_if(in_state(GameState::Loading)),
                handle_join_button_hover.run_if(in_state(GameState::Loading)),
                handle_multiplayer_back.run_if(in_state(GameState::Loading)),
            )
                .run_if(in_multiplayer),
        )
        .add_systems(OnExit(GameState::Loading), despawn_multiplayer_screen)
        .add_systems(
            OnEnter(GameState::MainMenu),
            cleanup_network.run_if(resource_exists::<SpacetimeConnection>),
        )
            // In-world multiplayer systems (position sync + remote players).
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
            // The first position update handles readiness after spawning.
            .add_systems(
                OnEnter(GameState::Loading),
                mark_out_of_world
                    .run_if(in_multiplayer)
                    .run_if(resource_exists::<SpacetimeConnection>),
            )
            // Despawn remote players when returning to the menu.
            .add_systems(
                OnEnter(GameState::MainMenu),
                cleanup_remote_players,
            );
    }
}
