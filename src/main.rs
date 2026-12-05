use std::error::Error;
use std::sync::Arc;

use brio_smart_tech::BrioSmartTech;
use brio_smart_tech::Color;
use btleplug::api::Manager as _;
use btleplug::platform::Manager;
use tokio::sync::Mutex;
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::Sender;
use tokio::sync::broadcast::channel;
use tokio::time::Duration;
use tokio::time::sleep;
use train_box::rpi_io::RpiIo;

#[derive(Debug, Clone)]
enum Message {
    Disconnected,
    Forward,
    Pause,
    Backward,
    ChangeColor,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let mut rpi_io = RpiIo::new()?;

    println!("Initializing BLE manager");
    let manager = Manager::new().await.unwrap();
    // Get the first bluetooth adapter
    let adapters = manager.adapters().await.unwrap();
    let central = adapters.first().unwrap();

    loop {
        println!("Searching for train");
        rpi_io.led_disconnected_set_high().await;
        rpi_io.led_connected_set_low().await;
        let train = BrioSmartTech::new(central).await?;
        println!("Device found");
        let (tx, rx) = channel(100);
        let tx = Arc::new(tx);
        let bf_tx = tx.clone();

        rpi_io
            .button_forward_set_async_interrupt(move |_event| {
                bf_tx.send(Message::Forward).unwrap();
            })
            .await?;

        let bb_tx = tx.clone();
        rpi_io
            .button_backward_set_async_interrupt(move |_event| {
                bb_tx.send(Message::Backward).unwrap();
            })
            .await?;

        let bp_tx = tx.clone();
        rpi_io
            .button_pause_set_async_interrupt(move |_event| {
                bp_tx.send(Message::ChangeColor).unwrap();
            })
            .await?;

        rpi_io.led_disconnected_set_low().await;
        rpi_io.led_connected_set_high().await;
        let watcher = tokio::task::spawn(watch_connected(train.clone(), tx.clone()));

        let _ = manage_train(train, rx)
            .await
            .inspect_err(|e| println!("{e}"));
        watcher.abort();
        println!("Disconnected");
    }
}

/// Sends `Message::Disconnected` once the train is no longer connected, or
/// once its connection state cannot be read.
async fn watch_connected(train: Arc<Mutex<BrioSmartTech>>, tx: Arc<Sender<Message>>) {
    loop {
        if !matches!(train.lock().await.is_connected().await, Ok(true)) {
            // No receiver left means the connection is already over.
            let _ = tx.send(Message::Disconnected);
            break;
        }
        sleep(Duration::from_secs(1)).await;
    }
}

async fn manage_train(
    train: Arc<Mutex<BrioSmartTech>>,
    mut rx: Receiver<Message>,
) -> Result<(), Box<dyn Error>> {
    enum State {
        Stopped,
        Forward,
        Backward,
    }

    let mut state = State::Stopped;
    let mut color = Color::Off;

    loop {
        let message = rx.recv().await.inspect_err(|e| eprintln!("{e}"));

        if message.is_err() {
            break;
        }

        let message = message.unwrap();

        match message {
            Message::Forward => {
                println!("Forward pressed");
                if matches!(state, State::Forward) {
                    train.lock().await.stop().await?;
                    state = State::Stopped;
                } else {
                    train.lock().await.forward(7).await?;
                    state = State::Forward;
                }
            }
            Message::Pause => {
                println!("Pause pressed");
                if !matches!(state, State::Stopped) {
                    train.lock().await.stop().await?;
                    state = State::Stopped;
                }
            }
            Message::Backward => {
                println!("Backward pressed");
                if matches!(state, State::Backward) {
                    train.lock().await.stop().await?;
                    state = State::Stopped;
                } else {
                    train.lock().await.backward(7).await?;
                    state = State::Backward;
                }
            }
            Message::ChangeColor => {
                color = color.next();
                println!("Change Color {color:?}");
                train.lock().await.set_color(color, 10).await?;
            }
            Message::Disconnected => return Ok(()),
        }
    }

    Ok(())
}
