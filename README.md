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

### Orientation cube

An orientation cube of [home-cubes](https://github.com/deltamelt/home-cubes)
can drive the train too: turned onto one side it drives the train forward, onto
another it stops it, onto a third it drives it backward. Only a turn acts: the
side the cube rests on when the box first hears it does nothing. The other
three sides do nothing, and a tap is only logged for now. The buttons keep
working, and the train obeys whichever was used last.

The cube is chosen by its address, and its three sides by their values, in the
settings of the service:

```sh
TRAIN_BOX_CUBE=D6:4F:A3:7C:E9:5B
TRAIN_BOX_CUBE_FORWARD=1
TRAIN_BOX_CUBE_STOP=2
TRAIN_BOX_CUBE_BACKWARD=4
```

The box logs each turn with the value of the side, which tells the values of
the sides of a cube. `train-box --help` lists every setting.

## Deployment

train-box runs as a systemd service on a Raspberry Pi 5 with a 64-bit
Raspberry Pi OS: the `train-box` service, under a user of its own that is
member of the `bluetooth` and `gpio` groups. It starts at boot, restarts after
an error, and stops and disconnects the train when it is stopped.

From the development machine, `mise run deploy` builds the working copy and
installs it over ssh, or installs a release when given its version. The user on
the Pi must be allowed to run sudo:

```sh
mise run deploy pi@raspberrypi.local        # the working copy
mise run deploy pi@raspberrypi.local 0.1.0  # a release
```

On the Pi itself, the installer of the latest release downloads it, checks its
checksum and installs it, then starts the service:

```sh
curl -fsSL https://github.com/Paluche/train-box/releases/latest/download/install.sh | sudo sh
```

Run either again to upgrade. The settings, kept across upgrades, are in
`/etc/train-box/train-box.env`, and the logs in the journal:

```sh
journalctl -u train-box -f
```

## Development

The development tools are installed with [mise](https://mise.jdx.dev) and
[uv](https://docs.astral.sh/uv/). From the repository root:

```sh
mise install    # Rust helpers, zig, prettier, Python, uv, jj
mise run setup  # Python tools, `jj fix` configuration, pre-commit hooks
```

The Python tools (gitlint, codespell, zizmor, pre-commit) live in the `.venv`
that mise activates when entering the repository. Formatting the Rust code
takes a nightly toolchain: `rustup toolchain install nightly`.

Formatters run through `jj fix`. The checks run with mise tasks, the same ones
the pull request workflow runs:

| Task                  | Check                                        |
| --------------------- | -------------------------------------------- |
| `mise run lint`       | every check below except the build and tests |
| `mise run fmt-check`  | Rust formatting (nightly rustfmt)            |
| `mise run clippy`     | clippy pedantic, warnings are errors         |
| `mise run deny`       | dependency licenses, advisories and sources  |
| `mise run build`      | build of every target, warnings are errors   |
| `mise run test`       | tests                                        |
| `mise run shellcheck` | shell scripts                                |
| `mise run gitlint`    | messages of the commits of the branch        |
| `mise run build-pi`   | release binary for the Raspberry Pi 5        |
| `mise run package`    | release archive for a target                 |
| `mise run deploy`     | installation on a Raspberry Pi over ssh      |

A release is published by pushing its tag, such as `v0.1.0`, on a commit of
`main` whose `Cargo.toml` has that version and whose `CHANGELOG.md` has a
section for it. The release workflow builds the archive, attests its
provenance and publishes it with the installer.

## License

MIT, see [LICENSE](LICENSE).
