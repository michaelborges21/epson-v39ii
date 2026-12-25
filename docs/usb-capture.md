**English** · [🇧🇷 Português](captura-usb.md)

# Installing Epson Scan 2 and capturing USB

Preparation for milestone 3. On 2026-12-23, Epson Scan 2 6.7.80.0 with plugin 1.0.0.6 installed and scanned on Ubuntu 26.04.1 with the real scanner, and the first capture was made. **Keep it installed** until our driver can scan.

## 1. Install

Download the **x86_64 .deb** bundle from the [official page](https://support.epson.net/linux/en/epsonscan2.php) to `~/Downloads` and unplug the scanner cable. Extract it and simulate the installation:

```bash
cd ~/Downloads
sha256sum epsonscan2-bundle-*.x86_64.deb.tar.gz
tar xzf epsonscan2-bundle-*.x86_64.deb.tar.gz
cd epsonscan2-bundle-*.x86_64.deb/
apt install -s ./core/*.deb ./plugins/*.deb
```

If the simulation shows no errors:

```bash
sudo apt install ./core/*.deb ./plugins/*.deb
```

If a dependency is missing, do not force it. One report on Arch only succeeded with the files from the RPM package, not the DEB ones.

## 2. Prove that it scans

Reconnect the scanner, put a sheet on the glass and run:

```bash
scanimage -L
scanimage -d "$(scanimage -f '%d%n' | grep '^epsonscan2' | head -1)" --mode Color --resolution 300 --format=png -o ~/test.png
```

- Epson's device starts with `epsonscan2:`. Ours starts with `v39ii:`.
- Without `--mode`, the image comes out in 1 bit, black and white only.
- The `epsonscan2:` name contains the **serial number**: delete it before pasting the output anywhere. The `esci2` in that name is a fixed text in the program, not the protocol in use.

`Error during device I/O` suggests the firmware was not loaded: reconnect the cable and try once more. Without a scan that works, there is nothing to capture.

## 3. Capture

The first capture was made with the script `capturar_v39ii.py`, which is not in this repository. It records only the scanner's traffic, masks the serial number and zeroes out the firmware chunks. The result goes to `~/v39ii-captura.tar.xz`, and the copy of the firmware to `~/v39ii-firmware`. The first round lost the end of the last step: `tcpdump` refused the stop signal, and the script packed the file before everything was written. `capturar_v39ii_2.py`, from the second round, fixed that and recorded 1200 and 2400 dpi, grayscale at 600 and the cancellation. Epson Scan 2 refused 4800 dpi. Any further round should use a tool written in Rust, at the owner's request. The manual method below has not been tested yet.

**Before you start:**

- The raw capture records the whole bus, including a keyboard connected to it. Do not type passwords.
- Use a sheet without personal data: the image goes along.
- The file contains the firmware and the serial number. Do not publish it or put it under version control, even filtered.

Start with the scanner unplugged. Replace the `1` in `usbmon1` with the bus that `lsusb` shows for it:

```bash
sudo modprobe usbmon
sudo tshark -i usbmon1 -w /tmp/v39ii-raw.pcapng
```

Plug in the scanner, open Epson Scan 2, scan a small area at 300 dpi in color and stop with Ctrl+C. Then filter, replacing `15` with the current `Device` in `lsusb`:

```bash
sudo tshark -r /tmp/v39ii-raw.pcapng -Y 'usb.device_address == 15' -w /tmp/v39ii.pcapng
```

The address changes on every reconnection. If the scanner reconnects by itself during the capture, include all the addresses it used.

The next captures are listed under [What is still to be found out](hardware-and-protocol.md#what-is-still-to-be-found-out). Record one action per file, to make comparison easier.
