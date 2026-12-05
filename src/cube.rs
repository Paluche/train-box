//! Orientation cubes of home-cubes, as remote controls of the train.
//!
//! A cube broadcasts its orientation in its manufacturer data, under the
//! company identifier of its model:
//!
//! - byte 0: one bit per side, the side the cube rests on;
//! - byte 1: the tap in bit 0 and, when bit 1 is set, the battery level in the
//!   high nibble, 0 (empty) to 15 (full);
//! - byte 2: the angle of the cube around its vertical axis, unused.
//!
//! With bit 7 of byte 0 set, the manufacturer data is the info of the firmware
//! of the cube instead, which the box ignores.
//!
//! The decoding comes from home-cubes: `crates/home-cubes/src/cube.rs` and
//! `cube_dfu::advert`. Keep them in step.

use std::fmt;

use crate::control::Direction;

/// Bit of byte 0 set in the info of a cube, clear in its reports.
const INFO_BIT: u8 = 1 << 7;
/// Bit of byte 1 set while the cube reports a tap.
const TAPPED: u8 = 1 << 0;
/// Bit of byte 1 set when its high nibble holds the battery level.
const BATTERY_REPORTED: u8 = 1 << 1;
/// Shift of the battery level in byte 1.
const BATTERY_SHIFT: u8 = 4;
/// Longest manufacturer data of a report, in bytes.
const REPORT_MAX_LENGTH: usize = 8;

/// One of the six sides of a cube.
///
/// Its value is the bit the cube reports when it rests on that side: 1, 2, 4,
/// 8, 16 or 32.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Side(u8);

impl Side {
    /// Values of the six sides.
    pub const VALUES: [u8; 6] = [1, 2, 4, 8, 16, 32];

    /// Creates a side from its value, `None` when it is not one of
    /// [`Side::VALUES`].
    #[must_use]
    pub fn new(value: u8) -> Option<Self> {
        Self::VALUES.contains(&value).then_some(Self(value))
    }

    /// Returns the value of the side.
    #[must_use]
    pub const fn value(self) -> u8 {
        self.0
    }
}

impl fmt::Display for Side {
    /// Writes the value of the side.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

/// A report of a cube: its orientation, its tap and its battery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    /// Side the cube rests on, `None` while it lies on an edge.
    pub side: Option<Side>,
    /// Whether the cube reports a tap.
    pub tapped: bool,
    /// Battery level, 0 (empty) to 15 (full), if the cube reports one.
    pub battery: Option<u8>,
}

impl Report {
    /// Decodes the manufacturer data of a cube, `None` when it is the info of
    /// the cube, or too long for a report.
    #[must_use]
    pub fn decode(data: &[u8]) -> Option<Self> {
        if data.len() > REPORT_MAX_LENGTH || data.first().is_some_and(|byte| byte & INFO_BIT != 0) {
            return None;
        }
        let mut bytes = [0; REPORT_MAX_LENGTH];
        bytes[..data.len()].copy_from_slice(data);
        let [sides, status, ..] = bytes;
        Some(Self {
            // As in home-cubes, the side is the low byte modulo 65.
            side: Side::new(sides % 65),
            tapped: status & TAPPED != 0,
            battery: (status & BATTERY_REPORTED != 0).then_some(status >> BATTERY_SHIFT),
        })
    }
}

/// What a report of a cube changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Changes {
    /// Side the cube was turned onto.
    pub turned: Option<Side>,
    /// Whether the cube was tapped.
    pub tapped: bool,
    /// New battery level of the cube.
    pub battery: Option<u8>,
}

/// Follows the reports of a cube, to tell its turns and taps.
#[derive(Debug, Clone, Copy, Default)]
pub struct Tracker {
    /// Last side the cube rested on.
    side: Option<Side>,
    /// Whether the last report gave a tap.
    tapped: bool,
    /// Last battery level the cube reported.
    battery: Option<u8>,
}

impl Tracker {
    /// Records a report, and gives what it changed.
    ///
    /// A turn is a side other than the last one: the first side heard is not
    /// a turn, and a report without side, while the cube lies on an edge,
    /// keeps the last one. A tap is a report giving it after one that did not.
    pub fn observe(&mut self, report: Report) -> Changes {
        let mut changes = Changes::default();
        if let Some(side) = report.side {
            if self.side.is_some_and(|last| last != side) {
                changes.turned = Some(side);
            }
            self.side = Some(side);
        }
        changes.tapped = report.tapped && !self.tapped;
        self.tapped = report.tapped;
        if report.battery.is_some() && report.battery != self.battery {
            changes.battery = report.battery;
            self.battery = report.battery;
        }
        changes
    }
}

/// Sides of the cube that drive the train.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sides {
    /// Side that drives the train forward.
    pub forward: Side,
    /// Side that stops the train.
    pub stop: Side,
    /// Side that drives the train backward.
    pub backward: Side,
}

impl Sides {
    /// Tells whether the three sides differ.
    #[must_use]
    pub fn are_distinct(&self) -> bool {
        self.forward != self.stop && self.forward != self.backward && self.stop != self.backward
    }

    /// Gives the direction of the train when the cube rests on `side`, `None`
    /// for a side that does not drive it.
    #[must_use]
    pub fn direction(&self, side: Side) -> Option<Direction> {
        if side == self.forward {
            Some(Direction::Forward)
        } else if side == self.stop {
            Some(Direction::Stopped)
        } else if side == self.backward {
            Some(Direction::Backward)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gives the side of a value of [`Side::VALUES`].
    fn side(value: u8) -> Side {
        Side::new(value).expect("the value is one of a side")
    }

    /// Gives a report of the cube resting on `side`, without tap or battery.
    fn on(value: u8) -> Report {
        Report {
            side: Some(side(value)),
            tapped: false,
            battery: None,
        }
    }

    #[test]
    fn decodes_a_report() {
        // Side 8, tapped, battery level 9.
        assert_eq!(
            Report::decode(&[0x08, 0x93, 0x00]),
            Some(Report {
                side: Some(side(8)),
                tapped: true,
                battery: Some(9),
            })
        );
        // A cube of the C firmware reports neither tap nor battery.
        assert_eq!(Report::decode(&[0x04]), Some(on(4)));
    }

    #[test]
    fn decodes_no_side_on_an_edge() {
        assert_eq!(
            Report::decode(&[0x0c, 0x00]).and_then(|report| report.side),
            None
        );
        assert_eq!(Report::decode(&[]).and_then(|report| report.side), None);
    }

    #[test]
    fn side_is_modulo_65() {
        assert_eq!(
            Report::decode(&[66]).and_then(|report| report.side),
            Some(side(1))
        );
    }

    #[test]
    fn ignores_the_info_and_long_data() {
        assert_eq!(Report::decode(&[0x81, 0x00, 0x00]), None);
        assert_eq!(Report::decode(&[0x01; 9]), None);
    }

    #[test]
    fn the_first_side_is_not_a_turn() {
        let mut tracker = Tracker::default();
        assert_eq!(tracker.observe(on(1)), Changes::default());
        assert_eq!(tracker.observe(on(1)), Changes::default());
        assert_eq!(tracker.observe(on(2)).turned, Some(side(2)));
    }

    #[test]
    fn an_edge_keeps_the_last_side() {
        let mut tracker = Tracker::default();
        tracker.observe(on(1));
        let edge = Report {
            side: None,
            tapped: false,
            battery: None,
        };
        assert_eq!(tracker.observe(edge), Changes::default());
        assert_eq!(tracker.observe(on(1)), Changes::default());
    }

    #[test]
    fn a_tap_is_reported_once() {
        let mut tracker = Tracker::default();
        tracker.observe(on(1));
        let tapped = Report {
            tapped: true,
            ..on(1)
        };
        assert!(tracker.observe(tapped).tapped);
        assert!(!tracker.observe(tapped).tapped);
        assert!(!tracker.observe(on(1)).tapped);
        assert!(tracker.observe(tapped).tapped);
    }

    #[test]
    fn a_tap_or_a_battery_level_is_not_a_turn() {
        let mut tracker = Tracker::default();
        tracker.observe(on(8));
        let report = Report {
            tapped: true,
            battery: Some(9),
            ..on(8)
        };
        let changes = tracker.observe(report);
        assert_eq!(changes.turned, None);
        assert_eq!(changes.battery, Some(9));
        assert_eq!(tracker.observe(report).battery, None);
    }

    #[test]
    fn sides_give_the_direction() {
        let sides = Sides {
            forward: side(1),
            stop: side(2),
            backward: side(4),
        };
        assert!(sides.are_distinct());
        assert_eq!(sides.direction(side(1)), Some(Direction::Forward));
        assert_eq!(sides.direction(side(2)), Some(Direction::Stopped));
        assert_eq!(sides.direction(side(4)), Some(Direction::Backward));
        assert_eq!(sides.direction(side(8)), None);
        assert!(
            !Sides {
                stop: side(1),
                ..sides
            }
            .are_distinct()
        );
    }
}
