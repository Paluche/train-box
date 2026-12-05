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
use brio_smart_tech::MAX_SPEED;
use btleplug::api::Central as _;
use btleplug::api::Manager as _;
use btleplug::api::ScanFilter;
use btleplug::platform::Adapter;
use btleplug::platform::Manager;
use tokio::signal::unix::Signal;
use tokio::signal::unix::SignalKind;
use tokio::signal::unix::signal;
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::RecvError;
use tokio::time::sleep;
use tracing::info;
use tracing::level_filters::LevelFilter;
use tracing::warn;
use tracing_subscriber::EnvFilter;
use train_box::control::Command;
use train_box::control::Control;
use train_box::control::Direction;
use train_box::rpi_io::Button;
use train_box::rpi_io::RpiIo;

/// Speed at which the train drives.
const SPEED: u8 = MAX_SPEED;
/// Intensity of the lights of the engine, from 0 to 15.
const LIGHT_INTENSITY: u8 = 10;
/// Interval between two checks of the connection to the train.
const CONNECTION_CHECK_INTERVAL: Duration = Duration::from_secs(1);
/// Interval between two looks for the train among the devices the scan found.
const SEARCH_INTERVAL: Duration = Duration::from_millis(500);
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

/// Connects to the train and drives it from the buttons, until SIGTERM or
/// SIGINT, or an error at start up. On a signal, the train is stopped and
/// disconnected.
#[tokio::main]
async fn main() -> Result<()> {
    init_logs();

    let mut shutdown = Shutdown::new()?;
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
    adapter
        .start_scan(ScanFilter::default())
        .await
        .context("cannot start the Bluetooth scan")?;

    loop {
        rpi_io.show_connected(false);
        info!("Looking for the train");
        let connection = tokio::select! {
            connection = connect(&adapter) => connection,
            () = shutdown.requested() => break,
        };
        let train = match connection {
            Ok(train) => Arc::new(train),
            Err(error) => {
                warn!("Cannot connect to the train: {error}");
                tokio::select! {
                    () = sleep(RETRY_DELAY) => continue,
                    () = shutdown.requested() => break,
                }
            }
        };
        info!("Connected to the train");
        rpi_io.show_connected(true);

        let watcher = tokio::spawn(watch_connection(Arc::clone(&train), events.clone()));
        let stopping = tokio::select! {
            () = drive(&train, events.subscribe()) => false,
            () = shutdown.requested() => true,
        };
        watcher.abort();
        if stopping {
            if let Err(error) = train.stop().await {
                warn!("Cannot stop the train: {error}");
            }
            if let Err(error) = train.disconnect().await {
                warn!("Cannot disconnect from the train: {error}");
            }
            break;
        }
        info!("Disconnected from the train");
    }

    rpi_io.switch_off();
    info!("Stopped");
    Ok(())
}

/// The signals asking the box to stop.
struct Shutdown {
    /// SIGTERM, which systemd sends to stop the service.
    terminate: Signal,
    /// SIGINT, sent by Ctrl-C.
    interrupt: Signal,
}

impl Shutdown {
    /// Listens to the signals, from now on.
    fn new() -> Result<Self> {
        Ok(Self {
            terminate: signal(SignalKind::terminate()).context("cannot listen to SIGTERM")?,
            interrupt: signal(SignalKind::interrupt()).context("cannot listen to SIGINT")?,
        })
    }

    /// Waits until one of the signals is received.
    ///
    /// Dropping the wait loses no signal: the next wait returns at once.
    async fn requested(&mut self) {
        let name = tokio::select! {
            _ = self.terminate.recv() => "SIGTERM",
            _ = self.interrupt.recv() => "SIGINT",
        };
        info!("Stopping on {name}");
    }
}

/// Waits for the scan to find the train, and connects to it.
async fn connect(adapter: &Adapter) -> brio_smart_tech::Result<BrioSmartTech> {
    loop {
        if let Some(peripheral) = BrioSmartTech::find(adapter).await? {
            return BrioSmartTech::connect(peripheral).await;
        }
        sleep(SEARCH_INTERVAL).await;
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
async fn watch_connection(train: Arc<BrioSmartTech>, events: broadcast::Sender<Event>) {
    loop {
        match train.is_connected().await {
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
async fn drive(train: &BrioSmartTech, mut events: broadcast::Receiver<Event>) {
    let mut control = Control::default();

    loop {
        let button = match events.recv().await {
            Ok(Event::Pressed(button)) => button,
            Ok(Event::Disconnected) | Err(RecvError::Closed) => return,
            Err(RecvError::Lagged(count)) => {
                warn!("{count} button presses dropped");
                continue;
            }
        };
        let command = control.command(button);
        info!("The {button} button is pressed: {command:?}");

        let result = match command {
            Command::Drive(Direction::Stopped) => train.stop().await,
            Command::Drive(Direction::Forward) => train.forward(SPEED).await,
            Command::Drive(Direction::Backward) => train.backward(SPEED).await,
            Command::SetColor(color) => train.set_color(color, LIGHT_INTENSITY).await,
        };
        match result {
            Ok(()) => control.apply(command),
            Err(error) => warn!("The train did not take {command:?}: {error}"),
        }
    }
}
