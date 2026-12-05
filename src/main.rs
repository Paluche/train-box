//! Drives a BRIO Smart Tech Sound engine from the buttons of the train box,
//! and from an orientation cube.
//!
//! The box looks for the engine, connects to it, and turns each button press
//! and each turn of the cube into a command, until the engine is disconnected.
//! It then looks for the engine again.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context as _;
use anyhow::Result;
use brio_smart_tech::BrioSmartTech;
use brio_smart_tech::MAX_SPEED;
use btleplug::api::BDAddr;
use btleplug::api::Central as _;
use btleplug::api::CentralEvent;
use btleplug::api::Manager as _;
use btleplug::api::Peripheral as _;
use btleplug::api::ScanFilter;
use btleplug::platform::Adapter;
use btleplug::platform::Manager;
use btleplug::platform::PeripheralId;
use clap::CommandFactory as _;
use clap::Parser;
use clap::error::ErrorKind;
use futures::StreamExt as _;
use tokio::signal::unix::Signal;
use tokio::signal::unix::SignalKind;
use tokio::signal::unix::signal;
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::RecvError;
use tokio::time::sleep;
use tracing::debug;
use tracing::info;
use tracing::level_filters::LevelFilter;
use tracing::warn;
use tracing_subscriber::EnvFilter;
use train_box::control::Command;
use train_box::control::Control;
use train_box::control::Direction;
use train_box::cube::Report;
use train_box::cube::Side;
use train_box::cube::Sides;
use train_box::cube::Tracker;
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

/// Settings of the box, from the command line or the environment.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Settings {
    /// Address of the orientation cube that drives the train, such as
    /// D6:4F:A3:7C:E9:5B. Without it, only the buttons drive the train.
    #[arg(
        long,
        env = "TRAIN_BOX_CUBE",
        requires_all = ["cube_forward", "cube_stop", "cube_backward"]
    )]
    cube: Option<BDAddr>,
    /// Company identifier of the manufacturer data holding the orientation of
    /// the cube, in decimal or in hexadecimal after 0x.
    #[arg(
        long,
        env = "TRAIN_BOX_CUBE_MANUFACTURER_ID",
        default_value = "0xFFFF",
        value_parser = parse_company_id
    )]
    cube_manufacturer_id: u16,
    /// Side of the cube that drives the train forward: 1, 2, 4, 8, 16 or 32.
    #[arg(long, env = "TRAIN_BOX_CUBE_FORWARD", value_parser = parse_side)]
    cube_forward: Option<Side>,
    /// Side of the cube that stops the train.
    #[arg(long, env = "TRAIN_BOX_CUBE_STOP", value_parser = parse_side)]
    cube_stop: Option<Side>,
    /// Side of the cube that drives the train backward.
    #[arg(long, env = "TRAIN_BOX_CUBE_BACKWARD", value_parser = parse_side)]
    cube_backward: Option<Side>,
}

/// The cube that drives the train, and what its sides do.
#[derive(Debug, Clone, Copy)]
struct CubeSettings {
    /// Address of the cube.
    address: BDAddr,
    /// Company identifier of the manufacturer data holding its orientation.
    manufacturer_id: u16,
    /// Sides that drive the train.
    sides: Sides,
}

impl Settings {
    /// Gives the settings of the cube, `None` without cube.
    ///
    /// Exits with the usage error of clap, status 2, when the sides of the
    /// cube are not three distinct sides.
    fn cube(&self) -> Option<CubeSettings> {
        let address = self.cube?;
        let (Some(forward), Some(stop), Some(backward)) =
            (self.cube_forward, self.cube_stop, self.cube_backward)
        else {
            // clap requires the three sides with the cube.
            Self::command()
                .error(
                    ErrorKind::MissingRequiredArgument,
                    "the cube needs its three sides",
                )
                .exit();
        };
        let sides = Sides {
            forward,
            stop,
            backward,
        };
        if !sides.are_distinct() {
            Self::command()
                .error(
                    ErrorKind::ArgumentConflict,
                    "the forward, stop and backward sides of the cube must differ",
                )
                .exit();
        }
        Some(CubeSettings {
            address,
            manufacturer_id: self.cube_manufacturer_id,
            sides,
        })
    }
}

/// Parses a company identifier, in decimal or in hexadecimal after `0x`.
fn parse_company_id(text: &str) -> Result<u16, std::num::ParseIntError> {
    match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hexadecimal) => u16::from_str_radix(hexadecimal, 16),
        None => text.parse(),
    }
}

/// Parses the value of a side of the cube.
fn parse_side(text: &str) -> Result<Side, String> {
    text.parse()
        .ok()
        .and_then(Side::new)
        .ok_or_else(|| format!("{text} is not a side, expected 1, 2, 4, 8, 16 or 32"))
}

/// Event handled while the train is connected.
#[derive(Debug, Clone, Copy)]
enum Event {
    /// A button was pressed.
    Pressed(Button),
    /// The cube was turned onto a side that drives the train.
    Turned(Direction),
    /// The train is no longer connected.
    Disconnected,
}

/// Connects to the train and drives it from the buttons, until SIGTERM or
/// SIGINT, or an error at start up. On a signal, the train is stopped and
/// disconnected.
#[tokio::main]
async fn main() -> Result<()> {
    let settings = Settings::parse();
    init_logs();
    let cube = settings.cube();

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
    if let Some(cube) = cube {
        tokio::spawn(follow_cube(adapter.clone(), cube, events.clone()));
    } else {
        info!("No cube: only the buttons drive the train");
    }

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

/// Follows the advertisements of the cube, and sends its turns to the
/// connection of the train, for as long as the box runs.
///
/// A failure of the Bluetooth stack is logged, and the cube followed again
/// after [`RETRY_DELAY`].
async fn follow_cube(adapter: Adapter, cube: CubeSettings, events: broadcast::Sender<Event>) {
    info!("Following the cube {}", cube.address);
    let mut tracker = Tracker::default();
    loop {
        if let Err(error) = follow_cube_advertisements(&adapter, cube, &mut tracker, &events).await
        {
            warn!("Cannot follow the cube: {error:#}");
        }
        sleep(RETRY_DELAY).await;
    }
}

/// Follows the advertisements of the cube until the stream of the
/// advertisements ends.
async fn follow_cube_advertisements(
    adapter: &Adapter,
    cube: CubeSettings,
    tracker: &mut Tracker,
    events: &broadcast::Sender<Event>,
) -> Result<()> {
    let mut advertisements = adapter
        .events()
        .await
        .context("cannot listen to the Bluetooth advertisements")?;
    // Whether each device that advertised under the company identifier of the
    // cube is the cube, to look up its address once.
    let mut is_cube: HashMap<PeripheralId, bool> = HashMap::new();
    while let Some(event) = advertisements.next().await {
        let CentralEvent::ManufacturerDataAdvertisement {
            id,
            manufacturer_data,
        } = event
        else {
            continue;
        };
        let Some(data) = manufacturer_data.get(&cube.manufacturer_id) else {
            continue;
        };
        let matches = if let Some(matches) = is_cube.get(&id) {
            *matches
        } else {
            let peripheral = adapter
                .peripheral(&id)
                .await
                .context("cannot read the address of a device")?;
            let matches = peripheral.address() == cube.address;
            is_cube.insert(id, matches);
            matches
        };
        if !matches {
            continue;
        }
        let Some(report) = Report::decode(data) else {
            debug!("The cube gave its info: {data:02x?}");
            continue;
        };
        let changes = tracker.observe(report);
        if let Some(battery) = changes.battery {
            info!("Battery of the cube: {battery}/15");
        }
        if changes.tapped {
            // The tap will start the sound recording of the engine, once its
            // command is known.
            info!("The cube is tapped");
        }
        if let Some(side) = changes.turned {
            if let Some(direction) = cube.sides.direction(side) {
                info!("The cube is turned onto side {side}: {direction:?}");
                let _ = events.send(Event::Turned(direction));
            } else {
                info!("The cube is turned onto side {side}, which does nothing");
            }
        }
    }
    anyhow::bail!("the stream of the Bluetooth advertisements ended")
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

/// Drives the train from the button presses and the turns of the cube, until
/// it is disconnected.
///
/// A command the train does not take is logged, the train keeps its direction
/// and color, and the next press is awaited: only a disconnection ends the
/// connection.
async fn drive(train: &BrioSmartTech, mut events: broadcast::Receiver<Event>) {
    let mut control = Control::default();

    loop {
        let command = match events.recv().await {
            Ok(Event::Pressed(button)) => {
                let command = control.command(button);
                info!("The {button} button is pressed: {command:?}");
                command
            }
            Ok(Event::Turned(direction)) => Command::Drive(direction),
            Ok(Event::Disconnected) | Err(RecvError::Closed) => return,
            Err(RecvError::Lagged(count)) => {
                warn!("{count} button presses or turns of the cube dropped");
                continue;
            }
        };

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
