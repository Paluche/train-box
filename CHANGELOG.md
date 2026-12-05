# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/2.0.0/),
and this project adheres to
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- `train-box` binary for the Raspberry Pi 5: it connects to a BRIO Smart Tech
  Sound engine over Bluetooth Low Energy and drives it from three buttons.
  The left and right buttons drive the train backward and forward, and stop it
  when pressed again. The central button switches the lights of the engine to
  their next color. Once the engine is disconnected, the box looks for it
  again.
- Two LEDs tell whether the box is looking for the engine or connected to it.
- Logs on standard error, filtered with `RUST_LOG`, at the info level by
  default. A command the engine does not take is logged and the box keeps
  listening to the buttons.
- On SIGTERM or SIGINT, the box stops the train and disconnects from it, so
  that it can be found again, switches its LEDs off and exits successfully.
- `train-box` systemd service for the Raspberry Pi 5, sandboxed under a user of
  its own, with an installer that installs or upgrades it from a release or a
  local archive. `mise run deploy` installs it over ssh.
- An orientation cube of home-cubes, chosen with `TRAIN_BOX_CUBE`, drives the
  train: the sides that `TRAIN_BOX_CUBE_FORWARD`, `TRAIN_BOX_CUBE_STOP` and
  `TRAIN_BOX_CUBE_BACKWARD` name drive it forward, stop it and drive it
  backward. Each turn of the cube is logged with its side.
- `train-box --help` lists the settings, each one also read from the
  environment. A setting refused exits with 2, which the service does not
  restart.
