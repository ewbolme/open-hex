//! Hooks by which a caller may time a game. The game loop itself reads no clock.

/// Is told when the parts of a game begin and end. It cannot influence the game.
pub(crate) trait GameTimer {
    /// The AI is about to play a power turn.
    fn power_turn_started(&mut self) {}
    /// The AI has played the power turn, or failed to.
    fn power_turn_finished(&mut self) {}
    /// The game is over; replay verification, if any, comes after this.
    fn game_finished(&mut self) {}
}

/// Timer of a game that nobody times.
pub(super) struct Untimed;

impl GameTimer for Untimed {}
