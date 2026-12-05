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

## Development

The development tools are installed with [mise](https://mise.jdx.dev) and
[uv](https://docs.astral.sh/uv/). From the repository root:

```sh
mise install    # cargo-deny, prettier, Python, uv, jj
mise run setup  # Python tools, `jj fix` configuration, pre-commit hooks
```

The Python tools (gitlint, codespell, zizmor, pre-commit) live in the `.venv`
that mise activates when entering the repository. Formatting the Rust code
takes a nightly toolchain: `rustup toolchain install nightly`.

Formatters run through `jj fix`. The checks run with mise tasks, the same ones
the pull request workflow runs:

| Task                 | Check                                        |
| -------------------- | -------------------------------------------- |
| `mise run lint`      | every check below except the build and tests |
| `mise run fmt-check` | Rust formatting (nightly rustfmt)            |
| `mise run clippy`    | clippy pedantic, warnings are errors         |
| `mise run deny`      | dependency licenses, advisories and sources  |
| `mise run build`     | build of every target, warnings are errors   |
| `mise run test`      | tests                                        |
| `mise run gitlint`   | messages of the commits of the branch        |

## License

MIT, see [LICENSE](LICENSE).
