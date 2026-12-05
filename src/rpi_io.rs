//! LEDs and buttons of the box, on the GPIO of the Raspberry Pi.
//!
//! # GPIO pin-out
//!
//! Careful to not mix-up pin numbers and GPIO numbers.
//!
//! ```text
//!                  SD card side
//!                  ┌────┬────┐
//!        3v3 power │ 01 │  2 │ 5V power
//!                  ├────┼────┤
//!     GPIO 2 (SDA) │ 03 │  4 │ 5V power
//!                  ├────┼────┤
//!     GPIO 3 (SCL) │ 05 │  6 │ Ground
//!                  ├────┼────┤
//!  GPIO 4 (GPCLK0) │ 07 │  8 │ GPIO 14 (TXD) LED - RED
//!                  ├────┼────┤
//!           Ground │ 09 │ 10 │ GPIO 15 (RXD) LED - BLUE
//!                  ├────┼────┤
//!          GPIO 17 │ 11 │ 12 │ GPIO 18 (PCM_CLK) Left button
//!                  ├────┼────┤
//!          GPIO 27 │ 13 │ 14 │ Ground
//!                  ├────┼────┤
//!          GPIO 22 │ 15 │ 16 │ GPIO 23 - Central button
//!                  ├────┼────┤
//!        3v3 power │ 17 │ 18 │ GPIO 24 - Right button
//!                  ├────┼────┤
//!   GPIO 10 (MOSI) │ 19 │ 20 │ Ground
//!                  ├────┼────┤
//!    GPIO 9 (MISO) │ 21 │ 22 │ GPIO 25
//!                  ├────┼────┤
//!   GPIO 11 (SCLK) │ 23 │ 24 │ GPIO 8 (CE0)
//!                  ├────┼────┤
//!           Ground │ 25 │ 26 │ GPIO 7 (CE1)
//!                  ├────┼────┤
//!   GPIO 0 (ID_SD) │ 27 │ 28 │ GPIO 1 (ID_SC)
//!                  ├────┼────┤
//!           GPIO 5 │ 29 │ 30 │ Ground
//!                  ├────┼────┤
//!           GPIO 6 │ 31 │ 32 │ GPIO 12 (PWM0)
//!                  ├────┼────┤
//!   GPIO 13 (PWM1) │ 33 │ 34 │ Ground
//!                  ├────┼────┤
//! GPIO 19 (PCM_FS) │ 35 │ 36 │ GPIO 16
//!                  ├────┼────┤
//!          GPIO 26 │ 37 │ 38 │ GPIO 20 (PCM_DIN)
//!                  ├────┼────┤
//!           Ground │ 39 │ 40 │ GPIO 21 (PCM_DOUT)
//!                  └────┴────┘
//!                 Ethernet side
//! ```

use std::fmt;
use std::time::Duration;

use rppal::gpio::Error;
use rppal::gpio::Gpio;
use rppal::gpio::InputPin;
use rppal::gpio::OutputPin;
use rppal::gpio::Trigger;

/// GPIO of the LED lit while the train is connected.
const LED_CONNECTED_GPIO: u8 = 14;
/// GPIO of the LED lit while the box looks for the train.
const LED_SEARCHING_GPIO: u8 = 15;
/// GPIO of the left button.
const BUTTON_LEFT_GPIO: u8 = 18;
/// GPIO of the central button.
const BUTTON_CENTRAL_GPIO: u8 = 23;
/// GPIO of the right button.
const BUTTON_RIGHT_GPIO: u8 = 24;
/// Time during which the bounces of a button are ignored.
const BUTTON_DEBOUNCE: Duration = Duration::from_millis(50);

/// A button of the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// Left button.
    Left,
    /// Central button.
    Central,
    /// Right button.
    Right,
}

impl Button {
    /// Every button of the box.
    pub const ALL: [Self; 3] = [Self::Left, Self::Central, Self::Right];
}

impl fmt::Display for Button {
    /// Writes the name of the button in lowercase, such as `left`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Left => "left",
            Self::Central => "central",
            Self::Right => "right",
        })
    }
}

/// The LEDs and buttons of the box.
pub struct RpiIo {
    /// LED lit while the train is connected.
    led_connected: OutputPin,
    /// LED lit while the box looks for the train.
    led_searching: OutputPin,
    /// Left button.
    button_left: InputPin,
    /// Central button.
    button_central: InputPin,
    /// Right button.
    button_right: InputPin,
}

impl RpiIo {
    /// Takes the GPIO of the LEDs and buttons, LEDs off.
    ///
    /// # Errors
    ///
    /// Fails when the GPIO cannot be accessed, such as on a machine that is
    /// not a Raspberry Pi, or when one of them is already in use.
    pub fn new() -> Result<Self, Error> {
        let gpio = Gpio::new()?;
        Ok(Self {
            led_connected: gpio.get(LED_CONNECTED_GPIO)?.into_output_low(),
            led_searching: gpio.get(LED_SEARCHING_GPIO)?.into_output_low(),
            button_left: gpio.get(BUTTON_LEFT_GPIO)?.into_input_pulldown(),
            button_central: gpio.get(BUTTON_CENTRAL_GPIO)?.into_input_pulldown(),
            button_right: gpio.get(BUTTON_RIGHT_GPIO)?.into_input_pulldown(),
        })
    }

    /// Lights the LED of the connected train, or else the LED of the search.
    pub fn show_connected(&mut self, connected: bool) {
        self.led_connected.write(connected.into());
        self.led_searching.write((!connected).into());
    }

    /// Switches both LEDs off.
    pub fn switch_off(&mut self) {
        self.led_connected.set_low();
        self.led_searching.set_low();
    }

    /// Calls `callback` from a thread of its own each time `button` is pressed,
    /// in place of any earlier callback of that button.
    ///
    /// # Errors
    ///
    /// Fails when the interrupt of the button cannot be set up.
    pub fn on_press<C>(&mut self, button: Button, mut callback: C) -> Result<(), Error>
    where
        C: FnMut() + Send + 'static,
    {
        let pin = match button {
            Button::Left => &mut self.button_left,
            Button::Central => &mut self.button_central,
            Button::Right => &mut self.button_right,
        };
        pin.set_async_interrupt(Trigger::RisingEdge, Some(BUTTON_DEBOUNCE), move |_| {
            callback();
        })
    }
}
