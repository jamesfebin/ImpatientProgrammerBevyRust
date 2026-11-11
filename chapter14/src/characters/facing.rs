use bevy::prelude::*;
use serde::{Serialize, Deserialize};

/// The direction a character is facing.
/// Separate from movement - character can face one way while moving another.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Facing {
    Up,
    Left,
    #[default]
    Down,
    Right,
}

impl Facing {
    pub fn from_velocity(velocity: Vec2) -> Self {
        if velocity.x.abs() > velocity.y.abs() {
            if velocity.x > 0.0 { Facing::Right } else { Facing::Left }
        } else {
            if velocity.y > 0.0 { Facing::Up } else { Facing::Down }
        }
    }
    
    /// Helper to map direction to row offset (0, 1, 2, 3)
    pub(crate) fn direction_index(self) -> usize {
        match self {
            Facing::Up => 0,
            Facing::Left => 1,
            Facing::Down => 2,
            Facing::Right => 3,
        }
    }

    /// Encode as a u8 for network sync (matches direction_index).
    pub fn to_u8(self) -> u8 {
        self.direction_index() as u8
    }

    /// Decode from a network u8, defaulting to Down on unknown values.
    pub fn from_u8(value: u8) -> Self {
        match value {
            0 => Facing::Up,
            1 => Facing::Left,
            3 => Facing::Right,
            _ => Facing::Down, // Handles Down (2) and any unrecognized value.
        }
    }
}