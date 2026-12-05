//! What the train does when a button of the box is pressed.

use brio_smart_tech::Color;

use crate::rpi_io::Button;

/// Direction in which the train drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// The train does not move.
    Stopped,
    /// The train drives forward.
    Forward,
    /// The train drives backward.
    Backward,
}

/// Command to send to the train.
#[derive(Debug, Clone, Copy)]
pub enum Command {
    /// Drive in this direction, or stop.
    Drive(Direction),
    /// Switch the lights of the engine to this color.
    SetColor(Color),
}

/// State of the train, as the commands it took left it.
#[derive(Debug, Clone, Copy)]
pub struct Control {
    /// Direction in which the train drives.
    direction: Direction,
    /// Color of the lights of the engine.
    color: Color,
}

impl Default for Control {
    /// State of a train just connected: stopped, lights off.
    fn default() -> Self {
        Self {
            direction: Direction::Stopped,
            color: Color::Off,
        }
    }
}

impl Control {
    /// Gives the command for a press of `button`.
    ///
    /// The left and right buttons drive the train backward and forward, and
    /// stop it when it already drives that way. The central button switches
    /// the lights to their next color.
    #[must_use]
    pub fn command(&self, button: Button) -> Command {
        let pressed = match button {
            Button::Left => Direction::Backward,
            Button::Right => Direction::Forward,
            Button::Central => return Command::SetColor(self.color.next()),
        };
        if self.direction == pressed {
            Command::Drive(Direction::Stopped)
        } else {
            Command::Drive(pressed)
        }
    }

    /// Records that the train took `command`.
    pub fn apply(&mut self, command: Command) {
        match command {
            Command::Drive(direction) => self.direction = direction,
            Command::SetColor(color) => self.color = color,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gives the command of a press of `button` and records it as taken.
    fn press(control: &mut Control, button: Button) -> Command {
        let command = control.command(button);
        control.apply(command);
        command
    }

    #[test]
    fn right_drives_forward_then_stops() {
        let mut control = Control::default();
        assert!(matches!(
            press(&mut control, Button::Right),
            Command::Drive(Direction::Forward)
        ));
        assert!(matches!(
            press(&mut control, Button::Right),
            Command::Drive(Direction::Stopped)
        ));
    }

    #[test]
    fn left_drives_backward_then_stops() {
        let mut control = Control::default();
        assert!(matches!(
            press(&mut control, Button::Left),
            Command::Drive(Direction::Backward)
        ));
        assert!(matches!(
            press(&mut control, Button::Left),
            Command::Drive(Direction::Stopped)
        ));
    }

    #[test]
    fn the_other_direction_reverses_without_stopping() {
        let mut control = Control::default();
        press(&mut control, Button::Right);
        assert!(matches!(
            press(&mut control, Button::Left),
            Command::Drive(Direction::Backward)
        ));
        assert!(matches!(
            press(&mut control, Button::Right),
            Command::Drive(Direction::Forward)
        ));
    }

    #[test]
    fn central_cycles_the_colors_without_moving() {
        let mut control = Control::default();
        assert!(matches!(
            press(&mut control, Button::Central),
            Command::SetColor(Color::Yellow)
        ));
        assert!(matches!(
            press(&mut control, Button::Central),
            Command::SetColor(Color::Orange)
        ));
        assert!(matches!(
            press(&mut control, Button::Right),
            Command::Drive(Direction::Forward)
        ));
    }

    #[test]
    fn a_refused_command_is_sent_again() {
        let control = Control::default();
        assert!(matches!(
            control.command(Button::Right),
            Command::Drive(Direction::Forward)
        ));
        assert!(matches!(
            control.command(Button::Right),
            Command::Drive(Direction::Forward)
        ));
        assert!(matches!(
            control.command(Button::Central),
            Command::SetColor(Color::Yellow)
        ));
        assert!(matches!(
            control.command(Button::Central),
            Command::SetColor(Color::Yellow)
        ));
    }
}
