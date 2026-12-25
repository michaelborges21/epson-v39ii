**English** · [🇧🇷 Português](guia-do-codigo.md)

# Code guide for people learning Rust

When you are learning Rust, you open a project and look for `main.rs`. Here there are **two**, and much of the code is in neither of them. This guide shows where to start, what each folder holds and what each `.rs` file does.

You do not need to have the scanner. Almost everything here works with a simulated one.

The names in the code are in English, but the comments and the text on the screen are in Portuguese. Where it matters, this guide gives the original and its translation.

- [Where is `main.rs`?](#where-is-mainrs)
- [The words you will come across](#the-words-you-will-come-across)
- [The folder map](#the-folder-map)
- [Where to start reading](#where-to-start-reading)
- [A scan, from the click to the PDF](#a-scan-from-the-click-to-the-pdf)
- [Every `.rs` file](#every-rs-file)
- [Rust concepts and where to see them](#rust-concepts-and-where-to-see-them)
- [Exercises without a scanner](#exercises-without-a-scanner)
- [I want to change something: where do I go?](#i-want-to-change-something-where-do-i-go)

## Where is `main.rs`?

The project is split into four parts. Each part is a **crate**: a package of Rust code that the compiler treats as one unit.

| Crate | Entry file | What it becomes when compiled |
|---|---|---|
| `v39ii-core` | [`lib.rs`](../crates/v39ii-core/src/lib.rs) | A library, used by the other three |
| `v39ii-cli` | [`main.rs`](../crates/v39ii-cli/src/main.rs) | The terminal program `v39ii-cli` |
| `v39ii-gui` | [`main.rs`](../crates/v39ii-gui/src/main.rs) | The desktop app, `v39ii-gui` |
| `sane-v39ii` | [`lib.rs`](../crates/sane-v39ii/src/lib.rs) | A library that SANE loads |

The rule is short:

- **`main.rs`** is the entry point of a **program**. It has the `main` function, and execution starts there.
- **`lib.rs`** is the entry point of a **library**. It has no `main`: other code calls its functions.

```mermaid
flowchart TD
    CLI["v39ii-cli<br/>main.rs"] --> CORE["v39ii-core<br/>lib.rs"]
    GUI["v39ii-gui<br/>main.rs"] --> CORE
    SANE["sane-v39ii<br/>lib.rs"] --> CORE
    CORE --> USB[Scanner, over USB]
```

The arrows go from the user to the one being used. The terminal, the app and SANE all need to talk to the same scanner. That is why this conversation was written only once, in `v39ii-core`, which does not know who called it.

The root [`Cargo.toml`](../Cargo.toml) gathers the four crates in a **workspace**: a group compiled together, with the same dependency versions and a single `target` folder.

## The words you will come across

**From Rust**

- **Module:** a piece of the crate, almost always one file. The line `mod image;` in `lib.rs` includes `image.rs`. Without that line, the compiler ignores the file.
- **`pub`:** makes an item visible outside its module. Without `pub`, it is internal.
- **`pub use`:** shows an item at another address. This is how the core's `lib.rs` chooses what the other crates can see.
- **Dependency:** someone else's crate, listed in `Cargo.toml`.

**From scanners**

- **Firmware:** the program that runs inside the scanner. The computer sends it every time the device is powered on.
- **Carriage:** the part that moves under the glass and reads the sheet.
- **Dpi:** dots per inch. More dpi means more detail and a larger file.
- **Recipe:** a text file with the commands to send, in order. The project keeps them in `recipes`.
- **Calibration:** the light measurement made before each page, so that the image does not come out striped.
- **SANE:** the system used by Linux scanning programs. A **backend** is the part of it that knows one model.

## The folder map

```text
epson-v39ii/
├── Cargo.toml              the workspace: crates, versions and style rules
├── Cargo.lock              the exact version of each dependency
├── crates/                 all the Rust code
│   ├── v39ii-core/         the core: talks to the scanner
│   │   ├── src/            the code
│   │   ├── recipes/        the recipes, one per recorded mode
│   │   └── testdata/       bytes recorded from the cable, for the tests to check
│   ├── v39ii-cli/          the terminal program
│   │   └── src/
│   ├── v39ii-gui/          the desktop app
│   │   ├── src/
│   │   └── fonts/          letters and icons built into the program
│   └── sane-v39ii/         the connection to SANE
│       ├── build.rs        runs before compilation
│       └── src/
├── docs/                   the documents, like this one, in English and Portuguese
│   ├── imagens/            the picture of the app used in the README
│   ├── releases/           what changed in each version, in English
│   └── versoes/            the same, in Portuguese
├── packaging/              scripts that install and that build the package
│   ├── deb/                texts and scripts that go inside the .deb
│   ├── desktop/            the app's shortcut in the applications menu
│   ├── sane/               the driver's registration with SANE
│   └── udev/               the permission to use the scanner without sudo
└── target/                 created by Cargo when compiling; does not go into Git
```

Each crate also has its own `Cargo.toml`, with its name, its dependencies and the kind of output.

The root also has [`README.md`](../README.md) (install and use) and its [Portuguese version](../README.pt-BR.md), [`LICENSE`](../LICENSE) and [`NOTICE`](../NOTICE) (license and notices) and [`CLAUDE.md`](../CLAUDE.md) (project rules for the coding assistant, in Portuguese).

## Where to start reading

Do not start with the app: it is the largest part. Follow this order, from the simplest to the densest.

1. **[`v39ii-cli/src/buttons.rs`](../crates/v39ii-cli/src/buttons.rs).** Short and complete: a loop, a `match` and errors with `?`.
2. **[`v39ii-cli/src/main.rs`](../crates/v39ii-cli/src/main.rs).** Read `main` and `run`. You will see a whole program use the core.
3. **[`v39ii-core/src/lib.rs`](../crates/v39ii-core/src/lib.rs).** The core's table of contents.
4. **[`v39ii-core/src/params.rs`](../crates/v39ii-core/src/params.rs).** Structs, enums and an easy calculation, with tests at the end of the file.
5. **[`v39ii-core/src/simulated.rs`](../crates/v39ii-core/src/simulated.rs).** The pretend scanner. It shows how to implement a trait from the standard library.
6. **[`v39ii-core/src/transport.rs`](../crates/v39ii-core/src/transport.rs)** and **[`protocol.rs`](../crates/v39ii-core/src/protocol.rs).** The conversation with the scanner.
7. **[`v39ii-gui/src/main.rs`](../crates/v39ii-gui/src/main.rs)** and **[`app.rs`](../crates/v39ii-gui/src/app.rs).** Now, yes, the app. In `app.rs`, look for `enum Message` and the `handle` function.

Leave `sane-v39ii` for last: it talks to C code and uses `unsafe`.

**How to read a file here.** The `//!` lines at the top, when present, say what it is for. The `///` lines explain the item right below. A `#[cfg(test)]` block, at the end, holds the tests, which are good usage examples.

Cargo turns these comments into a website, with search and links:

```bash
cargo doc --workspace --no-deps --document-private-items --open
```

## A scan, from the click to the PDF

The path of a page through the app, with the file responsible for each step:

| Step | What happens | File |
|---|---|---|
| 1 | The **Digitalizar** (Scan) button becomes the message `Message::Scan` | [`view.rs`](../crates/v39ii-gui/src/view.rs) |
| 2 | `App::handle` receives the message, and `App::start` builds the request: area, color and dpi | [`app.rs`](../crates/v39ii-gui/src/app.rs) |
| 3 | `Job::start` opens another thread, so that the window does not freeze, and creates a temporary PNG | [`job.rs`](../crates/v39ii-gui/src/job.rs) |
| 4 | The turn to use the scanner is reserved, and the button polling waits | [`scanner.rs`](../crates/v39ii-gui/src/scanner.rs) |
| 5 | The firmware is found on disk and checked | [`firmware.rs`](../crates/v39ii-core/src/firmware.rs) |
| 6 | The scanner is looked up on USB and opened | [`device.rs`](../crates/v39ii-core/src/device.rs) |
| 7 | The area in millimeters becomes motor steps and sensor lines | [`plan.rs`](../crates/v39ii-core/src/plan.rs) |
| 8 | The recipe is read and followed, command by command | [`recipe.rs`](../crates/v39ii-core/src/recipe.rs), [`protocol.rs`](../crates/v39ii-core/src/protocol.rs) |
| 9 | Each command goes through the cable as bytes | [`transport.rs`](../crates/v39ii-core/src/transport.rs) |
| 10 | The light is measured, and the correction is calculated | [`calibration.rs`](../crates/v39ii-core/src/calibration.rs) |
| 11 | The raw blocks become image lines, announced by `Event::Rows` | [`image.rs`](../crates/v39ii-core/src/image.rs) |
| 12 | The lines go to the PNG and to the reduced image on the screen | [`job.rs`](../crates/v39ii-gui/src/job.rs), [`thumbnail.rs`](../crates/v39ii-gui/src/thumbnail.rs) |
| 13 | The finished page joins the queue | [`app.rs`](../crates/v39ii-gui/src/app.rs), [`pages.rs`](../crates/v39ii-gui/src/pages.rs) |
| 14 | **Salvar Documento** (Save Document) applies the adjustments, reads the text (OCR) and writes the PDF | [`export.rs`](../crates/v39ii-gui/src/export.rs), [`raster.rs`](../crates/v39ii-gui/src/raster.rs), [`ocr.rs`](../crates/v39ii-gui/src/ocr.rs) |

With the simulated scanner, steps 4 to 11 are replaced by [`simulated.rs`](../crates/v39ii-core/src/simulated.rs). The rest of the code is the same.

**The other two paths:**

- **Terminal:** `v39ii-cli` calls the same function, `Scanner::scan`, and writes the PNG itself.
- **SANE:** the program asks for the image bit by bit, at its own pace. That is why the path is different, `Scanner::start_scan`, with a queue between the two ends, built in [`stream.rs`](../crates/v39ii-core/src/stream.rs).

## Every `.rs` file

### `v39ii-core`: the core

| File | What it does | Look for |
|---|---|---|
| [`lib.rs`](../crates/v39ii-core/src/lib.rs) | The crate's entry point: lists the modules and chooses what is public | `pub use` |
| [`params.rs`](../crates/v39ii-core/src/params.rs) | The person's request: color or grayscale, dpi and area. Calculates the image size | `ScanSettings`, `Area` |
| [`device.rs`](../crates/v39ii-core/src/device.rs) | Finds the scanner on USB, opens it and offers the main operations | `find_scanners`, `Scanner` |
| [`layout.rs`](../crates/v39ii-core/src/layout.rs) | Reads the device's USB description and checks that it is the expected one | `Layout`, `bulk_pair` |
| [`transport.rs`](../crates/v39ii-core/src/transport.rs) | Sends and receives bytes. It is the part that the tests replace with an emulated scanner | `trait Transport` |
| [`firmware.rs`](../crates/v39ii-core/src/firmware.rs) | Finds Epson's file on disk, or takes it out of the downloaded package, and checks that it is the right one, before anything is sent | `Firmware::load` |
| [`recipe.rs`](../crates/v39ii-core/src/recipe.rs) | Turns the text of a recipe into a list of steps | `parse`, `Step` |
| [`plan.rs`](../crates/v39ii-core/src/plan.rs) | Chooses the recipe and converts millimeters into motor steps and lines | `ScanPlan`, `Source` |
| [`protocol.rs`](../crates/v39ii-core/src/protocol.rs) | Conducts the conversation: sends, checks the response and stops at the first error | `Protocol`, `Event`, `Button` |
| [`calibration.rs`](../crates/v39ii-core/src/calibration.rs) | Calculates the light correction of each pixel | `Calibration` |
| [`image.rs`](../crates/v39ii-core/src/image.rs) | Joins the two halves of the sensor, aligns the colors and reduces the resolution | `Assembler` |
| [`stream.rs`](../crates/v39ii-core/src/stream.rs) | Scans in another thread and delivers the image through a queue, for SANE | `ImageStream` |
| [`png_file.rs`](../crates/v39ii-core/src/png_file.rs) | Creates a PNG that receives its lines bit by bit | `create_png` |
| [`simulated.rs`](../crates/v39ii-core/src/simulated.rs) | Generates a test image, without USB | `SimulatedScan` |
| [`error.rs`](../crates/v39ii-core/src/error.rs) | All the core's errors and the hint for each one | `enum Error`, `hint` |
| [`protocol_tests.rs`](../crates/v39ii-core/src/protocol_tests.rs) | An emulated scanner compares the driver with the real recording. Compiled only for tests | `Emulator` |

### `v39ii-cli`: the terminal

| File | What it does | Look for |
|---|---|---|
| [`main.rs`](../crates/v39ii-cli/src/main.rs) | Reads the arguments, calls the core, shows the percentage and handles Ctrl+C | `enum Command`, `run`, `scan` |
| [`buttons.rs`](../crates/v39ii-cli/src/buttons.rs) | The `buttons` command: for 30 seconds, shows what is pressed on the scanner | `run` |

### `v39ii-gui`: the desktop app

The app uses [Iced](https://iced.rs), a library for building interfaces in Rust. It organizes the program as a cycle:

```mermaid
flowchart LR
    E["State<br/>struct App"] -->|view draws| T[Screen]
    T -->|a click becomes a Message| U["update changes the state"]
    U --> E
```

The screen never changes by itself. It is always a drawing of the current state.

**The center**

| File | What it does | Look for |
|---|---|---|
| [`main.rs`](../crates/v39ii-gui/src/main.rs) | Configures the window and hands control over to Iced | `iced::application` |
| [`app.rs`](../crates/v39ii-gui/src/app.rs) | The state and the reaction to each message. It is the brain of the app | `App`, `Message`, `handle` |
| [`settings.rs`](../crates/v39ii-gui/src/settings.rs) | The fields of the panel and the profiles stored on disk | `Settings`, `Profile` |
| [`pages.rs`](../crates/v39ii-gui/src/pages.rs) | Each scanned page and what has to be redone when an adjustment changes | `Page`, `Preview` |

**What appears on the screen**

| File | What it does | Look for |
|---|---|---|
| [`view.rs`](../crates/v39ii-gui/src/view.rs) | Builds the screen: panel, buttons, page list, menus and questions | `App::view` |
| [`theme.rs`](../crates/v39ii-gui/src/theme.rs) | Colors, lettering and shapes | `dark` |
| [`drawings.rs`](../crates/v39ii-gui/src/drawings.rs) | The scanner icon, the dashed card and the waiting wheel | `enum Drawing` |
| [`stage.rs`](../crates/v39ii-gui/src/stage.rs) | The central area: image, zoom and mouse gestures | `Stage`, `Viewpoint` |
| [`crop.rs`](../crates/v39ii-gui/src/crop.rs) | The calculations for the rectangle the mouse draws over the glass | `grab`, `drag` |

**Scanning**

| File | What it does | Look for |
|---|---|---|
| [`job.rs`](../crates/v39ii-gui/src/job.rs) | Scans in another thread, tracks the progress and allows cancelling | `Job` |
| [`scanner.rs`](../crates/v39ii-gui/src/scanner.rs) | Polls the front buttons and makes sure the scanner has only one use at a time | `buttons`, `reserve` |
| [`thumbnail.rs`](../crates/v39ii-gui/src/thumbnail.rs) | Reduces the image as it arrives, without keeping the full page in memory | `Thumbnail` |

**What comes out**

| File | What it does | Look for |
|---|---|---|
| [`raster.rs`](../crates/v39ii-gui/src/raster.rs) | The image in pixels. Applies brightness, contrast, gamma, straightening and background cleanup | `Raster`, `Look` |
| [`export.rs`](../crates/v39ii-gui/src/export.rs) | Writes PDF, PNG, JPEG and JPEG XL | `Export::run` |
| [`ocr.rs`](../crates/v39ii-gui/src/ocr.rs) | Text recognition. Calls the Tesseract program and reads the words it found | `read`, `Word` |
| [`output.rs`](../crates/v39ii-gui/src/output.rs) | Folders, free file names and temporary files | `TempImage`, `write_whole` |
| [`email.rs`](../crates/v39ii-gui/src/email.rs) | Opens a message with the file attached | `compose` |
| [`print.rs`](../crates/v39ii-gui/src/print.rs) | Finds the printer and sends the file | `printer`, `send` |

### `sane-v39ii`: the connection to SANE

SANE is written in C. This crate becomes a `.so` file, a library that programs load while they run.

| File | What it does | Look for |
|---|---|---|
| [`lib.rs`](../crates/sane-v39ii/src/lib.rs) | The entry point. Translates the core's errors into SANE's numbers | `status_from` |
| [`ffi.rs`](../crates/sane-v39ii/src/ffi.rs) | *Foreign function interface.* The functions that C calls | `sane_v39ii_start`, `guard` |
| [`devices.rs`](../crates/sane-v39ii/src/devices.rs) | The list of scanners in SANE's format. Opens the real one or the simulated one | `Device`, `DeviceList` |
| [`handle.rs`](../crates/sane-v39ii/src/handle.rs) | A scanner opened by a program: settings, reading and cancelling | `Handle` |
| [`options.rs`](../crates/sane-v39ii/src/options.rs) | What the program offers to choose from: mode, resolution and area | `descriptor`, `get` |
| [`sys.rs`](../crates/sane-v39ii/src/sys.rs) | SANE's types written in Rust. It was generated by a tool: do not edit it | |
| [`build.rs`](../crates/sane-v39ii/build.rs) | Cargo runs it before compiling the crate, to adjust the final file | `main` |

`build.rs` also has a `main` function, but it is not a program for you to use: only Cargo calls it.

## Rust concepts and where to see them

From basic to advanced. Open the file and look for the name in the last column.

| Concept | What it is | Where to see it |
|---|---|---|
| `struct` and `impl` | Named data and its functions | `ScanSettings` in [`params.rs`](../crates/v39ii-core/src/params.rs) |
| `enum` and `match` | One value among fixed options. `match` makes you handle all of them | `ColorMode` in [`params.rs`](../crates/v39ii-core/src/params.rs) |
| `enum` with data | Each option carries what it needs | `Part` in [`recipe.rs`](../crates/v39ii-core/src/recipe.rs) |
| `Option` and `let … else` | A value that may be missing, with an early exit | `save_reading` in [`v39ii-cli/src/main.rs`](../crates/v39ii-cli/src/main.rs) |
| `Result` and `?` | An error as a value. `?` returns the error to the caller | `run` in [`buttons.rs`](../crates/v39ii-cli/src/buttons.rs) |
| Custom error | An enum in which each error has a message | `Error` in [`error.rs`](../crates/v39ii-core/src/error.rs) |
| Iterators | A sequence processed in stages | `find_scanners` in [`device.rs`](../crates/v39ii-core/src/device.rs) |
| Your own trait | A contract that different types fulfill | `Transport` in [`transport.rs`](../crates/v39ii-core/src/transport.rs) |
| Standard trait | Your type starts working with code that already exists | `impl Read` in [`simulated.rs`](../crates/v39ii-core/src/simulated.rs) |
| Generics | One piece of code that serves several types | `Protocol<T: Transport>` in [`protocol.rs`](../crates/v39ii-core/src/protocol.rs) |
| `Box<dyn Trait>` | A value whose type is only known at run time | `Device::start_scan` in [`devices.rs`](../crates/sane-v39ii/src/devices.rs) |
| Closure | A function without a name, passed as an argument | `on_event` in [`job.rs`](../crates/v39ii-gui/src/job.rs) |
| Lifetime (`'a`) | Guarantees that a reference does not outlive its data | `Event<'a>` in [`protocol.rs`](../crates/v39ii-core/src/protocol.rs) |
| `Drop` | Code that runs when the value ceases to exist | `TempImage` in [`output.rs`](../crates/v39ii-gui/src/output.rs) |
| Threads and channels | Tasks running at the same time, connected by a queue | `start` in [`stream.rs`](../crates/v39ii-core/src/stream.rs) |
| `Arc` and `Mutex` | Data shared by several threads, used by one at a time | `Shared` in [`job.rs`](../crates/v39ii-gui/src/job.rs) |
| `include_str!` | A text file built into the program at compile time | `COLOR_300` in [`plan.rs`](../crates/v39ii-core/src/plan.rs) |
| Tests | Functions with `#[test]`, next to the code | The end of [`params.rs`](../crates/v39ii-core/src/params.rs) |
| `unsafe` and C | Stretches of code where the compiler trusts you | [`ffi.rs`](../crates/sane-v39ii/src/ffi.rs) |

`unsafe` exists only in `sane-v39ii`. In the other three crates, the line `unsafe_code = "forbid"` in [`Cargo.toml`](../Cargo.toml) makes the compiler refuse it.

## Exercises without a scanner

Set up the project with Rust 1.93 or newer:

```bash
git clone https://github.com/michaelborges21/epson-v39ii
cd epson-v39ii
cargo test --workspace
```

> **If you have the scanner, keep it disconnected during the exercises.** The last one breaks a command on purpose.

To undo the changes of an exercise, use `git restore crates`. The command erases everything you changed in `crates` and have not committed yet.

### 1. See the app working

```bash
V39II_SIMULATE=1 cargo run -p v39ii-gui
```

Press F4, which stands in for the scanner's **Start** button. Then find, in [`app.rs`](../crates/v39ii-gui/src/app.rs), where F4 becomes `Button::Start`.

### 2. Change a color and break a test

In [`simulated.rs`](../crates/v39ii-core/src/simulated.rs), the `BARS` list has the colors of the test image. Change the second one, `[255, 255, 0]`, to `[255, 128, 0]`. Run the app again: yellow became orange. Now, the tests:

```bash
cargo test -p v39ii-core simulated
```

One of them fails and shows `left: [255, 128, 0]` and `right: [255, 255, 0]`: what came and what it expected. Find that test at the end of the file.

### 3. Write a test

How many pixels are there in a one-inch square (25.4 mm), in grayscale, at 75 dpi? At the end of [`params.rs`](../crates/v39ii-core/src/params.rs), inside `mod tests`, write a test that checks the width and the bytes per line.

```bash
cargo test -p v39ii-core params
```

<details>
<summary>One answer</summary>

```rust
#[test]
fn one_inch_square_in_gray() {
    let settings = ScanSettings {
        mode: ColorMode::Gray,
        dpi: 75,
        area: Area {
            left: 0.0,
            top: 0.0,
            right: 25.4,
            bottom: 25.4,
        },
    };
    let size = settings.image_size();
    assert_eq!(size.width, 75);
    assert_eq!(size.bytes_per_line, 75);
}
```

In color, the bytes per line would be 225: three per pixel.

</details>

### 4. Let the compiler guide you

In [`protocol.rs`](../crates/v39ii-core/src/protocol.rs), add a made-up button at the end of `enum Button`:

```rust
    /// A made-up button.
    Power,
```

```bash
cargo check --workspace --keep-going
```

The compiler points to the two `match` expressions that do not handle the new button, one in the terminal and the other in the app. This is how you change a large Rust project without forgetting a corner.

### 5. Watch the recording protect the driver

In [`recipes/cinza300.txt`](../crates/v39ii-core/recipes/cinza300.txt) (*cinza* means gray), find the first line with `1e 84` and change to `04` the `03` that comes right after the first `>`. The stretch should look like this:

```text
1e 84  < 06  > 04 00 00 fc 1f 02 00 01 00 00
```

```bash
cargo test -p v39ii-core replays
```

The test `replays_gray_300` fails: the emulated scanner compares every byte with the recording of the real scanner. **Undo it with `git restore crates` before reconnecting the scanner.** A wrong command can strain the motor.

## I want to change something: where do I go?

| I want to change | Start with |
|---|---|
| A text or button in the app | [`view.rs`](../crates/v39ii-gui/src/view.rs) |
| What happens on a click | `handle`, in [`app.rs`](../crates/v39ii-gui/src/app.rs) |
| A color in the app | [`theme.rs`](../crates/v39ii-gui/src/theme.rs) |
| An image adjustment | [`raster.rs`](../crates/v39ii-gui/src/raster.rs) |
| A file format | [`export.rs`](../crates/v39ii-gui/src/export.rs) |
| A terminal command | [`v39ii-cli/src/main.rs`](../crates/v39ii-cli/src/main.rs) |
| An error message or its hint | [`error.rs`](../crates/v39ii-core/src/error.rs) |
| An option that SANE shows | [`options.rs`](../crates/sane-v39ii/src/options.rs) |
| The conversation with the scanner | [protocol.md](protocol.md) first, code later |

Before submitting a change, run:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Where to go next

- [How it was made and how to make one](how-it-was-made.md): the story of the driver and the decisions behind the code.
- [protocol.md](protocol.md): the scanner's commands.
- [The official Rust book](https://doc.rust-lang.org/book/), for the concepts in the table.
