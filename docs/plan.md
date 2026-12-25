**English** · [🇧🇷 Português](plano.md)

# Driver plan

Move forward one milestone at a time, with the project owner's approval. The current status is in `CLAUDE.md`, in Portuguese.

## Scope of the first version

- Color and grayscale in 8 bits, at 300, 600 and 1200 dpi.
- 75 and 150 dpi by downscaling on the computer.
- 2400 dpi was also included, after the second recording.
- 4800 dpi is left for later. The desktop app is milestone 5, and the buttons are milestone 6.

The captures confirmed 300, 600, 1200 and 2400 dpi on the cable.

## Milestones

### 1. USB detection

- Without `sudo`, the CLI finds `04b8:013f`, claims interface 0 and shows the endpoints.
- Without permission or without a scanner, the error says what to do.

### 2. SANE skeleton

- `scanimage -L` lists the V39 II, and `scanimage -A` shows the options.
- In simulated mode, `scanimage` and simple-scan save a test image, and cancelling halfway does not hang.
- A forced `panic` becomes a SANE error and does not bring the application down.

### 3. Firmware and protocol

The code replays the 300 dpi grayscale recording and saves the sensor readings that the recording did not keep.

- `docs/protocol.md` describes the messages. The recipe in `crates/v39ii-core/recipes` has each one, with its time in the recording.
- The replay of the capture passes in the tests, without hardware. The test data contains no firmware and no serial number.
- `v39ii-cli firmware` takes the freshly powered scanner to the ready state five times in a row.
- `v39ii-cli scan` saves a recognizable PNG of the 15 mm strip at the top of the glass.

**Gate:** if the capture does not explain the protocol, stop and take the choice to the owner: extend the capture, call `es2intif` as an external process (which keeps a closed dependency) or end the project.

### 4. First scan

The `v39ii.conf` file was dropped: the firmware is looked up in `~/v39ii-firmware` and in the Epson Scan 2 folder.

- `v39ii-cli scan` saves a full page in PNG, at 300 dpi, in color and grayscale, with the right dimensions and colors.
- `scanimage` and simple-scan scan a full A4 page.
- Cancelling returns the carriage to the start, and the next scan works.
- The other resolutions come in once 300 dpi is stable.

### 5. Desktop app

- The window follows the owner's design: the same fields, with the same values, colors and measurements.
- Without a terminal, a person can preview, choose the area, scan several pages and save as PDF, PNG, JPEG or JPEG XL.
- Progress is shown throughout the scan, including the 7 minutes of 2400 dpi.
- Cancelling or closing halfway returns the carriage to the start, and the next scan works.
- No image is lost without a warning.

## Technical decisions

- **`nusb` instead of `rusb`:** it does not depend on libusb, allows several queued transfers and cancels the pending ones.
- **Transport behind the `Transport` trait:** the tests use recorded captures, and switching libraries affects a single file.
- **Image as a stream of lines:** a color A4 at 4800 dpi is 6.87 GB. Never keep the full page in memory.
- **Image libraries with permissive licenses:** `pdf-writer`, `jpeg-encoder` and `zune-jpegxl`. Lossy JPEG XL was left out: `jpegxl-rs` is GPL-3 and `jxl-encoder` is AGPL, and this repository uses Apache 2.0.
- **OCR with the `tesseract` program:** it runs separately and is optional.
- **App built with Iced:** the owner's choice. All in Rust, on X11 and Wayland, independent of the desktop environment. It talks directly to `v39ii-core`, without going through SANE, and so it can show the errors with their hints.

## SANE rules for the backend

Gathered from the code of SANE 1.4.0 and simple-scan 48.1:

- **Symbols:** the loader looks for `sane_v39ii_init`, `sane_v39ii_open` and so on. With only the generic names, the backend loads and does not work.
- **Unloading:** SANE calls `dlclose` in `sane_exit`, but `nusb` keeps a thread alive. Link the library with `-z nodelete`.
- **Cancelling:** `scanimage` calls `sane_cancel` inside a signal handler. There, only set an `AtomicBool`; leave the cleanup to the reading thread.
- **Reading:** `sane_read` blocks until there is data. If it gets zero bytes, simple-scan repeats the call without a pause.
- **Resolution:** use a list of values, not a range. simple-scan multiplies the value by the step of the range.
- **Area:** `tl-x`, `tl-y`, `br-x` and `br-y` are ranges in millimeters.
- **Options:** the count is at index 0. `source` has `Flatbed`; `mode` has `Color` and `Gray`.
- **FFI memory:** descriptors and strings live in the handle until `sane_close`.
- **Installation:** the library goes to `/usr/lib/x86_64-linux-gnu/sane/libsane-v39ii.so.1`, and `/etc/sane.d/dll.d/v39ii` contains the line `v39ii`.

## udev rule

`65-epson-v39ii.rules` must stay between 60 and 73:

- Before `73-seat-late.rules`, which applies `uaccess`.
- After `60-libsane1.rules`, which turns off USB suspend for devices that already have `libsane_matched`.

Keep `ACTION!="remove"`: since systemd 258, a rule restricted to `add` is not enough.

## Testing USB without the scanner

In milestone 1, a virtual V39 II was created in a QEMU VM with Ubuntu's 6.8 kernel and the `usbip-core` and `vhci-hcd` modules. A C program attaches a socketpair to `/sys/devices/platform/vhci_hcd.0/attach` and answers with the descriptors. Ubuntu's kernel does not ship `dummy_hcd`. That program is not in the repository; with the scanner on the desk, testing directly is simpler.
