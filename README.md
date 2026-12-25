**English** · [🇧🇷 Português](README.pt-BR.md)

# Epson V39 II on Linux

A free driver, written in Rust, for the **Epson Perfection V39 II** scanner (GT-S660, USB `04b8:013f`), with its own desktop app.

![The app window with a preview, the crop area and the page list](docs/imagens/janela.png)

*The app with the simulated scanner, which shows a test image.*

- **Desktop app:** preview, crop, multiple pages, image adjustments and searchable text (OCR in Portuguese). Saves to PDF, PNG, JPEG and JPEG XL.
- **Other programs:** works with simple-scan (Document Scanner) and `scanimage`.
- **Resolution:** color and grayscale, from 75 to 2400 dpi. A full page at 2400 dpi takes almost 7 minutes.
- **Scanner buttons:** PDF, E-mail, Copy and Start, while the app is open.

Tested on a real V39 II, on Ubuntu 26.04. See [what is proven and what still needs testing](docs/how-it-was-made.md#what-is-proven-and-what-is-not).

**The app, its messages and the code comments are in Portuguese.** This documentation shows the original text with a translation next to it, so you can find it on the screen.

This is an independent project, not affiliated with Epson.

## Install

For **Ubuntu 26.04, x86_64**.

1. **[Download the `.deb` file of the latest version](https://github.com/michaelborges21/epson-v39ii/releases/latest)**.
2. In the folder where you saved it, run:

   ```bash
   sudo apt install ./epson-v39ii_*_amd64.deb
   ```

3. Get the firmware, as the next section explains.
4. Reconnect the scanner cable and open **Epson V39 II** from your applications.

Have you used the `install-*.sh` scripts before? [Undo them](#uninstall-what-the-scripts-installed) **before** installing the package. Otherwise, the menu keeps opening the old app.

To remove it: `sudo apt purge epson-v39ii`.

### The Epson firmware

The scanner needs the file `esfw0282.bin`, which belongs to Epson and **is not in the package**. It is part of [Epson Scan 2 for Linux](https://support.epson.net/linux/en/epsonscan2.php). **You do not need to install Epson Scan 2:** downloading its package is enough.

1. On Epson's page, download the **64-bit deb** package to `~/Downloads`. Do not install it.
2. Run, without `sudo`:

   ```bash
   v39ii-cli install-firmware
   ```

The command takes only that file out of the package, checks that it is the tested firmware and stores it in `~/v39ii-firmware`. You do this once per user of the computer. If the package is in another folder, add its path at the end of the command. If Epson Scan 2 is already installed, the command copies the file from it, and you can uninstall it afterwards.

The tested firmware is the one from version 6.7.80.0. If Epson changes it in another version, the command refuses the file and writes nothing.

Use of the file follows Epson's license, which comes with the package. Read it first. It does not allow distributing the software to other people, which is why everyone downloads their own.

## Use

### With the app

1. Choose a **perfil** (profile) or set the fields yourself. The button next to it stores the settings in the profile.
2. **Prévia** (Preview, Ctrl+P) reads the whole glass. Drag over it to draw the crop area, or choose a size, such as A4.
3. **Digitalizar** (Scan, Ctrl+Enter) adds a page to the queue. Drag the pages to reorder them, and rotate or delete each one.
4. **Salvar Documento** (Save Document, Ctrl+S) writes straight to `~/Documentos/Digitalizações`. The arrow next to it has **Salvar como…** (Save as…) and the option to change the folder.

The formats are PDF, PNG, JPEG and JPEG XL (lossless only). The image adjustments (brightness, contrast, gamma, straightening and background cleanup) apply to all pages and do not touch what has already been read. Color and resolution are fixed for each page when it is scanned.

Searchable text in the PDF (OCR) uses Tesseract. The `.deb` package already brings it in; if it is missing, the app shows how to install it.

**Scanner buttons**, while the app is open (minimized counts too), from left to right:

- **PDF:** scans with the settings on the screen and saves a PDF with just that page in the destination folder.
- **E-mail:** does the same and opens a message with the PDF attached. Some programs, and webmail, ignore the attachment; in that case, drag the file from the folder.
- **Copy:** prints the page on the system's default printer, without leaving a file behind. It only shrinks what does not fit on the sheet. With no printer installed, it warns you and does not scan.
- **Start:** does the same as **Digitalizar**.

If you open the app right after turning the scanner on, wait about 10 seconds: the buttons only respond once the firmware is loaded. If they stop responding, reconnect the cable.

Ctrl with the mouse wheel zooms the image. Ctrl + and Ctrl − change the size of the interface.

If you cancel or close halfway, the app waits for the scanner to finish the page, so the carriage can return to its starting position.

### In other programs

```bash
scanimage -L
```

The list should show `Epson Perfection V39 II`. To scan, use simple-scan or run this, replacing the name with the one from your list:

```bash
scanimage -d v39ii:usb:001:015 --mode Color --resolution 300 --format=png -o scan.png
```

If you cancel, the scanner finishes the page before accepting another one.

### From the command line

Close Epson Scan 2 and simple-scan, put the sheet on the glass and run, without `sudo`:

```bash
v39ii-cli scan                          # full page, color, 300 dpi
v39ii-cli scan --mode gray --dpi 150 -o sheet.png
v39ii-cli scan --height 15              # only a 15 mm strip
v39ii-cli list                          # shows the connected scanners
v39ii-cli descriptors                   # opens the scanner and shows its endpoints
```

With `-v`, it shows each step. The firmware is sent automatically when it is missing; to use a file from another folder, pass `--firmware path`. With `--readings folder`, `scan` stores the raw calibration data for diagnosis.

Ctrl+C discards the image, but the scanner finishes the page. A second Ctrl+C exits right away, and you then have to reconnect the cable.

## Common problems

| Message | What to do |
|---|---|
| `nenhum Epson V39 II (04b8:013f) encontrado` (no Epson V39 II found) | Check the cable and see whether `lsusb` shows `04b8:013f`. |
| `sem permissão para abrir ...` (no permission to open ...) | Reconnect the cable. If it persists, install the package or run `./packaging/install-udev.sh`. Over SSH, join the `scanner` group. |
| `o scanner está em uso por outro programa` (the scanner is in use by another program) | Close Epson Scan 2, simple-scan or any other scanning program. |
| `scanimage -L` does not show the V39 II | Run `SANE_DEBUG_DLL=3 scanimage -L 2>&1 \| grep v39ii` and see whether the library was loaded. |
| `Error during device I/O` while scanning | Run with `SANE_DEBUG_V39II=1` to see the cause. If it is not missing firmware, reconnect the cable. |
| `resposta inesperada` (unexpected response) or `tempo esgotado` (timed out) | Unplug the USB cable, wait 10 seconds and reconnect it. The message says which command it stopped at. |

SANE only passes along an error code. To see the driver's full message, use `SANE_DEBUG_V39II=1` (up to `4` for more detail).

To check the permission, run `getfacl` on the path that `list` shows. Your user should appear with `rw-`.

## For developers

Want to know how the driver came to be, or do the same for another scanner? Read [How it was made and how to make one](docs/how-it-was-made.md). The protocol is in [docs/protocol.md](docs/protocol.md).

**Learning Rust?** Start with the [code guide](docs/code-guide.md): where `main.rs` is, what each folder and file does, and exercises that do not need the scanner.

### Build and test

Requires Rust 1.93 or newer. The tests do not need the scanner.

```bash
cargo build --release
cargo test
V39II_SIMULATE=1 ./target/release/v39ii-gui     # the app, without the scanner
```

In the app with the simulated scanner, F1 to F4 stand in for the four buttons.

The simulated scanner also shows up in other programs, once the SANE backend is installed:

```bash
V39II_SIMULATE=1 scanimage -d v39ii:simulated --format=png -o test.png
V39II_SIMULATE=1 simple-scan
```

The image has color bars at the top, a gradient at the bottom and a black square in the top left corner.

### Install without the package

For development, the scripts install straight from the compiled code. Do not use them together with the package: both write the SANE backend to the same place.

```bash
sudo apt install cargo acl sane-utils
cargo build --release
./packaging/install-udev.sh
./packaging/install-sane.sh
./packaging/install-gui.sh       # no sudo needed; adds the app to your applications
```

The other scripts ask for `sudo` only to copy files and reload the udev rule. The rule grants access to the scanner to whoever is logged in at the computer and to the `scanner` group.

### Build the package

```bash
sudo apt install cargo dpkg-dev
cargo install cargo-deb --locked
./packaging/build-deb.sh         # the file goes to target/debian
```

The recipe is in `crates/v39ii-gui/Cargo.toml`, under `[package.metadata.deb]`. The version comes from the root `Cargo.toml`.

### Uninstall what the scripts installed

In the repository folder:

```bash
./packaging/uninstall-gui.sh
./packaging/uninstall-sane.sh
sudo rm -f /etc/udev/rules.d/65-epson-v39ii.rules
```

Do this before installing the package: afterwards, `uninstall-sane.sh` deletes the package's library.

### Expected descriptors

| Field | Value |
|---|---|
| USB ID | `04b8:013f` |
| Class | `ff/ff/ff` |
| Interface | 0, alternate setting 0 |
| Bulk IN | `0x81`, 512 bytes |
| Bulk OUT | `0x02`, 512 bytes |

There is no interrupt endpoint.

### Layout

The [code guide](docs/code-guide.md) explains every file. In short:

- `crates/v39ii-core`: USB access and errors, independent of the command line and of SANE.
- `crates/v39ii-cli`: the `v39ii-cli` program.
- `crates/v39ii-gui`: the scanning app.
- `crates/sane-v39ii`: the `libsane-v39ii.so.1` library, which SANE loads.
- `packaging`: the udev rule, the SANE registration, the install scripts and the one that builds the `.deb` package.

#### SANE bindings

`crates/sane-v39ii/src/sys.rs` describes the types of `sane.h` in Rust. It was generated from `sane.h` 1.4.0 and only needs to be regenerated if that file changes:

```bash
bindgen /usr/include/sane/sane.h --allowlist-type 'SANE_.*' --allowlist-var 'SANE_.*' \
    --blocklist-type SANE_Auth_Data --no-prepend-enum-name \
    --default-macro-constant-type signed --rust-target 1.85 --rust-edition 2024 \
    --raw-line '// Como refazer este arquivo: veja "Bindings do SANE" no README.' \
    -o crates/sane-v39ii/src/sys.rs
```

The firmware and the USB captures are not in the repository: the firmware belongs to Epson, and the captures may contain the serial number.

## License

Copyright 2026 Michael Borges. Distributed under the [Apache License 2.0](LICENSE).

This is not an official product of Seiko Epson Corporation, nor is it affiliated with or endorsed by it. "Epson" and "Epson Perfection" are its trademarks, mentioned only to identify the compatible scanner.

The fonts in `crates/v39ii-gui/fonts` have their own licenses, kept in the same folder. The [NOTICE](NOTICE) file gathers these notices.
