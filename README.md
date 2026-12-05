# train-box

A box of three buttons and two LEDs, wired to a Raspberry Pi 5, that drives a
BRIO Smart Tech Sound engine over Bluetooth Low Energy. Children press the
buttons, the train moves.

The box looks for the engine, connects to it, then turns each button press
into a command. Once the engine is switched off or out of range, the box looks
for it again.

| Button  | GPIO | Press                                                  |
| ------- | ---- | ------------------------------------------------------ |
| Left    | 18   | Drives backward, or stops if the train drives backward |
| Central | 23   | Switches the lights of the engine to their next color  |
| Right   | 24   | Drives forward, or stops if the train drives forward   |

| LED  | GPIO | Lit while                         |
| ---- | ---- | --------------------------------- |
| Red  | 14   | the engine is connected           |
| Blue | 15   | the box is looking for the engine |

The buttons connect their GPIO to 3.3 V: the inputs are pulled down and react
to the rising edge. The full pin-out is in `src/rpi_io.rs`.

The engine is controlled through
[brio-smart-tech](https://github.com/Paluche/brio-smart-tech).

## License

MIT, see [LICENSE](LICENSE).
