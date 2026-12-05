//! Drives a BRIO Smart Tech Sound engine from the buttons of the train box.
//!
//! The box looks for the engine, connects to it, and turns each button press
//! into a command, until the engine is disconnected. It then looks for the
//! engine again.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Context as _;
use anyhow::Result;
use brio_smart_tech::BrioSmartTech;
use brio_smart_tech::Color;
use btleplug::api::Manager as _;
use btleplug::platform::Manager;
use tokio::sync::Mutex;
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::RecvError;
use tokio::time::sleep;
use tracing::info;
use tracing::level_filters::LevelFilter;
use tracing::warn;
use tracing_subscriber::EnvFilter;
use train_box::rpi_io::Button;
use train_box::rpi_io::RpiIo;

/// Speed at which the train drives, from 1 to 7.
const SPEED: u8 = 7;
/// Intensity of the lights of the engine, from 0 to 15.
const LIGHT_INTENSITY: u8 = 10;
/// Interval between two checks of the connection to the train.
const CONNECTION_CHECK_INTERVAL: Duration = Duration::from_secs(1);
/// Delay before looking for the train again after a failed connection.
const RETRY_DELAY: Duration = Duration::from_secs(5);
/// Events kept for the connection before the oldest are dropped.
const EVENT_QUEUE: usize = 16;

/// Event handled while the train is connected.
#[derive(Debug, Clone, Copy)]
enum Event {
    /// A button was pressed.
    Pressed(Button),
    /// The train is no longer connected.
    Disconnected,
}

/// Direction in which the train drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    /// The train does not move.
    Stopped,
    /// The train drives forward.
    Forward,
    /// The train drives backward.
    Backward,
}

/// Connects to the train and drives it from the buttons, until an error at
/// start up.
#[tokio::main]
async fn main() -> Result<()> {
    init_logs();

    let mut rpi_io = RpiIo::new().context("cannot take the GPIO of the LEDs and buttons")?;

    // A press is only received while the train is connected: the connection
    // subscribes to the events, and sending without subscriber drops it.
    let (events, _) = broadcast::channel(EVENT_QUEUE);
    for button in Button::ALL {
        let events = events.clone();
        rpi_io
            .on_press(button, move || {
                let _ = events.send(Event::Pressed(button));
            })
            .with_context(|| format!("cannot watch the {button} button"))?;
    }

    let manager = Manager::new()
        .await
        .context("cannot reach BlueZ over D-Bus")?;
    let adapter = manager
        .adapters()
        .await
        .context("cannot list the Bluetooth adapters")?
        .into_iter()
        .next()
        .context("no Bluetooth adapter")?;

    loop {
        rpi_io.show_connected(false);
        info!("Looking for the train");
        let train = match BrioSmartTech::new(&adapter).await {
            Ok(train) => train,
            Err(error) => {
                warn!("Cannot connect to the train: {error}");
                sleep(RETRY_DELAY).await;
                continue;
            }
        };
        info!("Connected to the train");
        rpi_io.show_connected(true);

        let watcher = tokio::spawn(watch_connection(Arc::clone(&train), events.clone()));
        drive(&train, events.subscribe()).await;
        watcher.abort();
        info!("Disconnected from the train");
    }
}

/// Sets up the logs, filtered with `RUST_LOG`, at the info level by default.
///
/// Under journald, which stamps each line itself, the time is left out.
fn init_logs() {
    let filter = EnvFilter::builder()
        .with_default_directive(LevelFilter::INFO.into())
        .from_env_lossy();
    let logs = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr);
    if std::env::var_os("JOURNAL_STREAM").is_some() {
        logs.without_time().init();
    } else {
        logs.init();
    }
}

/// Sends [`Event::Disconnected`] once the train is no longer connected, or
/// once its connection state cannot be read.
async fn watch_connection(train: Arc<Mutex<BrioSmartTech>>, events: broadcast::Sender<Event>) {
    loop {
        match train.lock().await.is_connected().await {
            Ok(true) => {}
            Ok(false) => break,
            Err(error) => {
                warn!("Cannot read the connection state of the train: {error}");
                break;
            }
        }
        sleep(CONNECTION_CHECK_INTERVAL).await;
    }
    // No receiver left means the connection is already over.
    let _ = events.send(Event::Disconnected);
}

/// Drives the train from the button presses until it is disconnected.
///
/// A command the train does not take is logged, the train keeps its direction
/// and color, and the next press is awaited: only a disconnection ends the
/// connection.
async fn drive(train: &Mutex<BrioSmartTech>, mut events: broadcast::Receiver<Event>) {
    let mut direction = Direction::Stopped;
    let mut color = Color::Off;

    loop {
        let button = match events.recv().await {
            Ok(Event::Pressed(button)) => button,
            Ok(Event::Disconnected) | Err(RecvError::Closed) => return,
            Err(RecvError::Lagged(count)) => {
                warn!("{count} button presses dropped");
                continue;
            }
        };
        info!("The {button} button is pressed");

        let train = train.lock().await;
        let result = match button {
            Button::Left | Button::Right => {
                let pressed = if button == Button::Left {
                    Direction::Backward
                } else {
                    Direction::Forward
                };
                // Pressing the button of the direction the train drives in
                // stops it.
                let next = if direction == pressed {
                    Direction::Stopped
                } else {
                    pressed
                };
                let result = match next {
                    Direction::Stopped => train.stop().await,
                    Direction::Forward => train.forward(SPEED).await,
                    Direction::Backward => train.backward(SPEED).await,
                };
                if result.is_ok() {
                    direction = next;
                }
                result
            }
            Button::Central => {
                let next = color.next();
                let result = train.set_color(next, LIGHT_INTENSITY).await;
                if result.is_ok() {
                    color = next;
                }
                result
            }
        };
        if let Err(error) = result {
            warn!("The train did not take the command of the {button} button: {error}");
        }
    }
}
