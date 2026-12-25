**English** · [🇧🇷 Português](como-foi-feito.md)

# How it was made and how to make one: a driver for a scanner with closed firmware

The Epson Perfection V39 II (GT-S660) had no free driver that we knew of. On Linux, it depends on Epson Scan 2, and the part that talks to the scanner there is a closed source plugin. This document tells how an independent driver came to be, in Rust, and how to repeat the journey with another device.

- **[Part 1: how it was made](#part-1-how-it-was-made).** The story, the techniques, the architecture and the dead ends.
- **[Part 2: how to make one](#part-2-how-to-make-one).** A guide for another scanner.
- **[What is proven and what is not](#what-is-proven-and-what-is-not).** For those who want to trust it, or distrust it, with good reason.

The exact protocol values are in [protocol.md](protocol.md). To install and use the driver, see the [README](../README.md).

> This project is independent, not affiliated with Epson. The scanner's firmware belongs to Epson, is not in this repository and is not reproduced here.

**Who made it.** Michael Borges is the Rust developer and the architect of the project: he set the goal, made the technical decisions, operated and tested the scanner and approved each step. Claude, Anthropic's AI, was the code copilot: the code, the analysis of the recordings and the documents were made with its help, and the Git history records each one's commits. The "we" in this text is the two of them.

---

# Part 1: how it was made

## The one-minute summary

1. We plugged in the scanner and read how it introduces itself over USB.
2. We recorded the conversation between Epson's program and the scanner.
3. In that conversation, we separated what is fixed from what changes with the request.
4. We wrote a program that repeats the conversation and stops at the first strange response.
5. Little by little, we replaced the recorded values with calculated ones.
6. Around that, we built what a person uses: command line, SANE, app and buttons.

We did not open or decompile Epson's plugin. The method was to observe from the outside: what goes in, what comes out, and which calculation connects the two.

## Three words to follow along

- **Firmware:** the program that runs inside the scanner. The V39 II does not store it: the computer has to send it every time the device is powered on.
- **Protocol:** the language spoken on the cable. Which bytes the computer sends, in what order, and what the scanner answers.
- **SANE:** the system that Linux scanning programs use to find scanners. A *backend* is the translator for a specific model.

## Timeline

Times are in Brasília time (UTC-3). The commits and other documents in the repository sometimes use UTC, three hours ahead, and so they say December 25 for things that happened on the evening of the 24th.

| When | What happened | Record |
|---|---|---|
| Dec 23, afternoon | The program finds the real scanner, without `sudo` | PR 1 |
| Dec 23, afternoon | The scanner shows up in `scanimage` and simple-scan, but does not scan yet | PR 3 |
| Dec 23, 5 pm | First USB recording analyzed. The driver sends the firmware and takes its first image: 15 mm of a blank sheet | PR 4 |
| Dec 23, 6 pm | Full page in color at 300 dpi, also through simple-scan | PR 5 |
| Dec 24, 6 pm | Full pages at 600, 1200 and 2400 dpi, with a scare along the way | PR 6 |
| Dec 24, evening | The app is approved, after being redone to follow Michael's design. The four front buttons respond | PRs 7 and 8 |
| Dec 24, 10 pm | License, printing, `.deb` package, gamma adjustment and large pages with less memory | PRs 9 to 12 |

From the first commit to the last of these PRs, less than 32 hours went by, breaks included. The speed came from short tests: every doubt became a command, and the real scanner answered.

## The decisions that shaped the project

| Decision | Why | What it cost |
|---|---|---|
| Run in user space, without a kernel module | Linux already lets an ordinary program talk to a USB device. A bug brings down the program, not the system | A permission rule (udev) to install |
| Install Epson's program only to record | It was the only source for the V39 II protocol | Having a closed program on the machine for a while |
| Never invent a command | One wrong byte can move the motor at the wrong time | Some features were left out, such as 4800 dpi |
| One milestone at a time, with approval | Mistakes show up early and cheap | More rounds of testing with a person in front of the scanner |
| Everything in Rust | Michael's choice. The same core serves the command line, SANE and the app | The two recording scripts were written in Python, before this preference |
| Apache 2.0 license | It allows broad use, with attribution | No code or dependency that is only GPL or AGPL |

## Where each discovery came from

| Source | What it gave us |
|---|---|
| The scanner's own USB descriptors | Identification, communication channels, absence of an interrupt channel |
| USB recording with Epson Scan 2 | Firmware upload, order and format of the commands, values for each resolution, end of the scan, cancellation |
| The open source code of Epson Scan 2, read in an [unofficial mirror](https://github.com/mfeldheim/epsonscan2) | The internal model name, the resolutions requested, the role of the closed plugin and the fact that, on Linux, it does not query the buttons |
| Readings made by our driver | The light correction calculation and the measurements that change at each power-on |
| Documentation of the older V39, in [makkara/epson-v39](https://github.com/makkara/epson-v39) | The buttons command, `1E 85`. In the analysis of the first recording, it also served as a comparison and a source of hypotheses, including about the format of the light correction table |

About the last row: the older V39 project is GPL, and part of its documentation came from its author's analysis of Epson binaries. We did not copy code. We treated everything from there as a hypothesis until the V39 II confirmed it. The light correction formula described there was not used: ours was deduced from the readings.

## The techniques, one by one

### 1. Let the device introduce itself

Every USB device describes itself when it is plugged in:

```bash
lsusb -d 04b8:013f                    # confirms that it is connected
sudo lsusb -v -d 04b8:013f            # shows the descriptors
```

The second output includes the serial number, on the `iSerial` line. Delete it before pasting it anywhere.

What it said:

- Class `ff/ff/ff`, "vendor specific". There is no standard protocol to build on.
- One *bulk* input channel (`0x81`) and one output channel (`0x02`), of 512 bytes. The whole conversation goes through them.
- No interrupt channel. So the buttons do not notify: someone has to ask.

The project started with a data sheet that said the opposite about the buttons, got the firmware wrong and named another protocol. **The device beats the document.**

### 2. Find the border between open and closed

The open source code of Epson Scan 2 shows commands from the ESC/I family. The temptation was to send them to the scanner. The same code, however, shows that they go to another program, the `es2intif` plugin, over a connection inside the computer. Only the plugin talks to the cable.

```mermaid
flowchart LR
    A[Epson Scan 2<br/>open source] -->|ESC/I| B[es2intif<br/>closed plugin]
    B -->|unknown protocol| C[Scanner]
    D((USB recording)) -.->|observes here| C
    E[Our driver] -->|the same language| C
```

The recording confirmed it: a different language travels on the cable. Knowing where to look saved us the wrong attempt.

### 3. Record the cable

Linux has a module, `usbmon`, that copies USB traffic. A script started `tcpdump` and then asked Epson's program for the scans. The essentials:

```bash
sudo modprobe usbmon
sudo tcpdump -i usbmon0 -s 0 -U -w - > raw.pcap       # all the USB traffic of the computer
scanimage -d "$EPSON_DEVICE" --mode Color --resolution 300 \
    -l 0 -t 0 -x 210 -y 15 --format=png -o 1-color300.png
```

The script took four precautions that we recommend copying:

- **Only the scanner goes to disk.** `usbmon0` sees everything, keyboard included. The other devices were discarded while still in memory.
- **The serial number becomes `X`**, in ASCII and in UTF-16.
- **The firmware chunks become zeros.** Only their position in the file was noted.
- **The scanner starts powered off**, so that the firmware upload is part of the recording.

### 4. Change one thing at a time

The scans were chosen like an experiment:

| Recording | What changes | What it teaches |
|---|---|---|
| Color, 300 dpi, top at 0 | Reference | |
| The same one, repeated | Nothing | What is a counter, a clock or a state |
| Grayscale, 300 dpi | Only the mode | Which bytes say "color" |
| Color, 300 dpi, top at 100 mm | Position and height | How the motor counts |
| Color, 600 dpi | Resolution | Width, blocks and motor mode |

A second round brought grayscale at 600, color and grayscale at 1200, color at 2400, two attempts at 4800 and a cancellation. The strips were only a few millimeters tall: that is enough to understand the protocol.

### 5. Discover the grammar before the meaning

Before knowing what a command does, you can see the shape of the exchange. Here, each command has 2 bytes, and `06` is the scanner's "ok":

```text
Query      > 1B 03                         < 18 00
Action     > 1E 05                         < 06
Setting    > 1E 11   < 06   > parameters   < 06
```

`1B 03` kept repeating, with few possible responses. From the moment each one appeared, we could read them: `08 00` before the firmware, `18 00` when the next command came right after, `58 00` with the carriage moving. It is the question "are you ready?".

### 6. Turn numbers into calculations

This command appeared before a 290 mm page, in color, at 300 dpi:

```text
1E 41   C1 00  E1 0A  D6 11 00 00  01 01 03 80 80 00 00 64 00 A0  21 00 00 00
```

Read with the lowest byte first, the fields become numbers:

| Bytes | Value | The calculation that matches |
|---|---|---|
| `C1 00` | 193 | First pixel, the same in all of them |
| `E1 0A` | 2785 | 193 + 2592 pixels of width |
| `D6 11 00 00` | 4566 | 290 mm at 400 lines per inch |
| `21 00 00 00` | 33 | Lines in each USB block |

The last row has independent proof. A color line takes 2592 x 3 = 7776 bytes. 256 KiB holds 33 whole lines. That is 33 x 7776 = 256,608 bytes, and the cable showed blocks of 256,616. Each block has 8 bytes left over. And 4566 lines in blocks of 33 make 139 blocks, exactly as many as the recording has.

We still do not know what those 8 bytes say. The driver ignores them, and the protocol document records the open question.

**The rule:** a calculation only goes into the driver if it matches in every recording. Matching in one may be a coincidence.

### 7. Compare with the right answer

The image does not arrive ready. What let us decipher it was having both sides: the raw line on the cable and the PNG that Epson made from it.

Only one raw line survived the recording, for a reason told further down. It was enough. We tried different ways of assembling it until the line matched the one in the PNG:

```text
On the cable:  E0 D0 E1 D1 E2 D2 ...    pixels of the two halves, interleaved
Left  (E):     E0 E1 E2 ...             1296 pixels, in order
Right (D):     D216 D217 ... D1295 D0 ... D215     arrives rotated by 216 pixels
```

With this assembly, the correlation with the PNG was 0.9875, and it dropped with any neighboring rotation or margin. At higher resolutions, the same pattern appears enlarged: 432, 864 and 1728 pixels.

A stain on the test sheet gave the confirmation on the device. It crossed the center of the image without a break. Not every stain is a problem.

### 8. Repeat before understanding

The first driver was almost a tape recorder. Each recording became a text recipe, which the program follows line by line:

```text
   1.855  1e 11  < 06  > 04  < 06
   1.849  1e 87  < 06  > 00  <~ 01 00 f4 ff e8 ff
   3.980  1e 01  < 06  > {posicao}  < 06
```

- `>` is the computer and `<` is the scanner.
- `<` requires an identical response. If it does not come, the driver stops sending.
- `<~` marks a measurement that may vary: the driver checks only its size.
- `{posicao}` ("position") is a value the driver calculates.

Our knowledge grows whenever a recorded value becomes a `{name}`. What we do not understand is still repeated as it was seen, and the file shows that openly.

### 9. Use the driver itself as an instrument

The USB recording came out with a hole: 310 large blocks from the scanner had a size and a time, but no content. The likely cause is the way Linux hands memory to `usbmon` on that computer.

Without those readings, we had no light correction. The way out was to repeat the commands with our driver and store what the scanner answered. The program that was trying to scan became the missing probe:

```bash
v39ii-cli scan --height 15 --readings readings -o strip.png
```

### 10. Deduce the light correction

Each pixel of the sensor has its own "zero" and its own sensitivity. If this is not corrected, the image comes out striped. The scanner measures both before each page, with the light off and over an internal white strip. The computer calculates a table and sends it back.

We had Epson's table, in the recording, and the readings, from our driver. What was missing was the calculation between them:

```mermaid
flowchart LR
    A[Dark reading] --> C[Zero of each pixel<br/>8 bits]
    B[White reading] --> D[Gain of each pixel<br/>8 bits]
    A --> D
    C --> E[Table sent<br/>to the scanner]
    D --> E
```

The zero part followed the dark reading with correlations of 0.995 and 0.999, one per sensor half. The gain part followed the light with 0.996 and 0.994. The slopes came out as round fractions, 1/16 and 1/64, a sign of a division made on purpose.

At 1200 and 2400 dpi in color, a different byte appeared, `74` instead of `64`. In those two tables, the maximum gain was 128, precisely where the normal scale would overflow 8 bits. Epson doubles the unit when the value does not fit. Our driver does the same.

The calculation is not identical to Epson's: one of the levels came out 1.5% lower. The measurements were from different power-ons of the scanner, and we do not know whether that is the cause. The differences are in [protocol.md](protocol.md#calibration-d).

### 11. Prove it in strips, then on the page

No resolution made its debut on a full page. The order was:

1. Emulated scanner, which checks the bytes.
2. A strip of 5 to 15 mm on the real scanner.
3. A full page on the real scanner.

The lower part of the glass, in the first full page, was calculated: the available recording stopped around 215 mm from the top. The instruction was to pull the cable at the slightest strange noise. The text came out sharp all the way to the end of the glass.

### 12. Measure the image, do not just look

After the first color page, measuring showed red, green and blue out of step by 0.2 pixel. The eye barely notices. The reason is physical: the colors are read one after the other, with the carriage moving. The driver compensates by a third of a raw line to each side, and the error measured in PNG dropped to 0.01 pixel at 300 dpi.

The first "after" measurement was misleading: it came from a PDF with a JPEG inside, and JPEG disguises this defect. **Measure in a lossless format.**

### 13. Ask without moving anything

The buttons did not show up in any recording, because Epson's program on Linux does not query them. The first test repeated four queries already recorded, which had never moved the carriage, while each button was pressed. Result: zero change across four buttons.

There were two paths: record Epson's program on a virtual Windows machine, or consult the documentation of the older V39. Michael chose the second. It pointed to `1E 85`, and the V39 II answered:

| Response | `01` | `02` | `03` | `04` | `00` |
|---|---|---|---|---|---|
| Button | Start | Copy | E-mail | PDF | none |

Since it was a command never seen on this model, the test stopped at any response outside these five.

## The case of the carriage that would not move

*December 24, late afternoon. A scanner, a book on the glass and a scan that would not end.*

The day's test was four full pages: 300, 600, 1200 and 2400 dpi. The 300 one came out. The 600 one came out. Then the message arrived: the 1200 scan had stopped halfway, and stopped it remained.

The carriage, motionless under the glass. Not a sound. The terminal did not say how much was left. Claude, called to testify, declared that this was not normal and ordered the evidence collected: processes, files, disk space. Then it passed sentence: pull the cable.

Michael tried Ctrl+C. Nothing. He pulled the cable. He plugged it back in. The carriage was still in the middle of the glass, without so much as a peep.

Then someone read the evidence.

The 1200 page had been ready for minutes, whole, without a scratch. The one at work was the **2400**. It had 4 minutes and 22 seconds on the job, 656 MB already written and the processor busy. It had not frozen. It was *scanning*.

At 2400 dpi, the carriage moves less than a millimeter per second, in absolute silence. There was no crime. The victim was alive, in the middle of a shift, and was unplugged by order of the detective, with about two thirds of the way done.

That left a carriage stopped in the middle of the glass. Pushing it by hand was forbidden. With the cable reconnected and the program run again, it went home on its own. The check strips matched the previous page without a single pixel of difference.

In the second session, the program already showed the percentage and a notice: *"A 2400 dpi, o carro parece parado, mas anda."* ("At 2400 dpi, the carriage looks stopped, but it moves.") Nobody touched the cable. The counter climbed to the end, in **403 seconds**, and delivered 20,400 x 28,082 pixels. Michael's verdict on that day's pages fit in one word: "perfeitas!" ("perfect!").

**What the story left us:**

- A slow and silent program looks, from the outside, just like a frozen one. Show the progress.
- Before pulling the cable, see whether the output file is growing.
- The culprit was the advice, not the scanner.

## The architecture of the driver

There are four pieces. The core knows how to talk to the scanner and does not know who called it.

```mermaid
flowchart TB
    U1[Terminal] --> CLI[v39ii-cli]
    U2[scanimage, simple-scan] --> SANE[sane-v39ii<br/>SANE library]
    U3[App and buttons] --> GUI[v39ii-gui<br/>Iced]
    CLI --> CORE
    SANE --> CORE
    GUI --> CORE
    subgraph CORE[v39ii-core]
        direction TB
        P[params, plan<br/>area in steps and lines] --> R[recipe, protocol<br/>recipe and conversation]
        R --> T[Transport<br/>byte exchange]
        R --> K[calibration<br/>light correction]
        R --> I[image<br/>line assembly]
    end
    T --> USB[nusb] --> S[Scanner]
    T -.-> E[Emulated scanner<br/>in the tests]
```

| Piece | What it does |
|---|---|
| `v39ii-core` | USB, firmware, protocol, light correction, image and errors with hints |
| `v39ii-cli` | Diagnosis and scanning in the terminal |
| `sane-v39ii` | Translation to SANE, in a library that programs load |
| `v39ii-gui` | App with pages, crop, adjustments, PDF, OCR, buttons and printing |

### The path of a page

```mermaid
sequenceDiagram
    participant P as Program
    participant D as Driver
    participant S as Scanner
    P->>D: area, color and resolution
    D->>S: are you ready? (1B 03)
    opt no firmware
        D->>S: firmware
        S-->>D: ready, about 9 s later
    end
    D->>S: sensor and light settings
    S-->>D: dark and white readings
    D->>S: correction table
    D->>S: move the carriage to the top of the area
    D->>S: start the image (1E 47)
    loop each block, up to 256 KiB
        S-->>D: raw lines
        D-->>P: assembled lines
    end
    D->>S: finish (1B 40)
    S-->>D: ok, when the carriage returns
```

### Design choices worth explaining

- **The transport is a replaceable part.** The protocol only knows "send" and "receive". In the tests, an emulated scanner takes the place of the cable.
- **The image flows in lines.** A color page at 2400 dpi is 1.7 GB. One thread reads the scanner, and the program consumes the lines. If it stops consuming and 256 MB pile up, the image is discarded, but the scanner finishes.
- **Cancelling does not stop the carriage.** In the recorded cancellation, Epson Scan 2 sent no special command: it read the page to the end and closed. We do the same. A stop command may exist, but we have not seen it.
- **The first error ends the conversation.** After an unexpected response, the next byte could be understood as something else. The driver stops and asks for the cable to be reconnected.
- **The firmware is checked before it is sent.** If the SHA-256 is not that of the file seen in the recording, nothing is sent.
- **The serial number does not leave the core.** It is erased from the readings before they reach the caller.
- **SANE runs inside other people's programs.** A serious error of ours becomes a SANE error code instead of bringing simple-scan down.
- **The app does not hold on to the scanner.** It opens it every 250 ms, asks about the buttons and lets go, so that other programs can use it.

### The three pretend scanners

They have similar names and prove different things:

| Which | What it proves | What it does not prove |
|---|---|---|
| **Emulated**, in the Cargo tests | That the bytes sent are the same as in the recording, in order, and that errors stop the conversation | That the device accepts an area never recorded |
| **Simulated**, with `V39II_SIMULATE=1` | That the app and SANE work from start to finish | Nothing about USB or the protocol |
| **Virtual**, in a QEMU machine, used in milestones 1 and 2 | That USB detection, permission and claiming work | Nothing about scanning |

The emulated one compares the driver with bytes extracted directly from the recording, not with the recipe the driver uses. If both came from the same file, a mistake in it would go unnoticed.

## The commands of the job

The capture commands are in technique 3. These are the everyday ones:

```bash
# Build and check
cargo build --release
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check

# Talk to the scanner, from the most harmless to the one that moves the carriage
v39ii-cli list                                   # only lists
v39ii-cli descriptors                            # opens it and shows the channels
v39ii-cli firmware                               # sends the firmware
v39ii-cli buttons                                # shows the buttons pressed
v39ii-cli scan --height 15 -o strip.png          # 15 mm from the top
v39ii-cli scan --dpi 600 -o page.png             # full page

# Through SANE
scanimage -L
SANE_DEBUG_V39II=1 scanimage -L                  # with the driver's log
V39II_SIMULATE=1 scanimage -d v39ii:simulated --format=png -o test.png

# USB access permission
getfacl "$(v39ii-cli list | cut -d' ' -f1)"

# Investigate a process that looks stopped
ps -o etime,time,stat,args -C v39ii-cli          # elapsed and processor time
ls -l page.png                                   # is the file growing?
```

## The dead ends

| What we tried or assumed | What happened | What we did |
|---|---|---|
| Trusting the initial data sheet | It was wrong about the protocol, the firmware, the buttons and the permission rule | From then on, what the device shows is what counts |
| Requiring responses identical to the recorded ones | The first real `scan` stopped at `1E 87`. The five recordings agreed because the scanner was not power cycled between them | We separated measurements from fixed responses |
| Stopping `tcpdump` with a signal | The system refused, and the end of the last recording was lost | The second script stopped it another way |
| Copying the firmware again in the second round | The copy was read-only, and the script failed | We fixed the script |
| Recording 4800 dpi | Epson Scan 2 itself refused, with the message "Document feeder out of documents". The scanner does not even have a feeder | Left out: without a recording, there is no command |
| Finding the cancel command | The recording of the cancellation shows none | We read to the end, as Epson does |
| Reading the buttons with the known queries | None of them changes | Documentation of the older V39 |
| Measuring the color fringes in a PDF | The JPEG hid the defect | We measured in PNG |
| Testing virtual USB with `dummy_hcd` | Ubuntu's kernel does not ship that module | We used `usbip-core` and `vhci-hcd` |
| An app in egui, then the first one in Iced | Michael wanted the app identical to his design, not similar | We redid it, comparing it side by side with the design |
| Lossy JPEG XL | The encoders we found in Rust are GPL or AGPL | Lossless only |

---

# Part 2: how to make one

This guide is for a USB scanner that works with a closed program and does not work with a free one. Our case was Linux, but the logic applies to other devices and systems.

## Before you start

**See whether someone has already done it.** Look up the USB ID in the [SANE list of devices](http://www.sane-project.org/sane-supported-devices.html) and in public repositories. A documented sibling model saves days.

**Check what you are allowed to do.** The rules on reverse engineering and interoperability change from country to country, and the program's license also matters. This text is not legal advice. What we did: observe the traffic of our own device, without decompiling programs, and distribute nothing from the manufacturer.

**Accept the risk.** A wrong command can strain the motor or write to permanent memory. This guide reduces that risk, but does not eliminate it.

**What you need:**

- The device, working with the official program.
- A computer where you can record USB.
- A test sheet without personal data, with vivid colors, text and sharp edges.
- Patience for 15 mm tests.

## The path

```mermaid
flowchart TD
    A[1. Descriptors] --> B[2. Official program scans]
    B --> C[3. Controlled recordings]
    C --> D[4. Grammar and calculations]
    D --> E[5. Emulator]
    E --> F[6. Replay on the device]
    F -->|strange response| D
    F --> G[7. Image and calibration]
    G -->|a reading is missing| F
    G --> H[8. Generalize in strips]
    H -->|a mode is missing| C
    H --> I[9. SANE and app]
```

Each step ends with a condition. Do not move on without it.

### 1. Get to know the device

```bash
lsusb                                  # find the ID, in the format 04b8:013f
sudo lsusb -v -d VENDOR:PRODUCT
```

Write down the class, interfaces and endpoints. If the class is a standard one, such as *Still Image* (`06`), you may not even need a new driver.

**Move on when** a program of yours opens the device and claims the interface, without `sudo` and without sending anything. On Linux, this takes a udev rule. [Ours](../packaging/udev/65-epson-v39ii.rules) uses `uaccess`, which grants access to the device only to whoever is in the session. Do not use `MODE="0666"`, which grants it to everyone.

### 2. Get the official program working

Install it and scan a sheet. If there is open source code, read it to find out which part talks to USB.

**Move on when** a scan comes out right. Without that, there is nothing to record.

### 3. Record

Find the device's bus with `lsusb`, turn the device off and start:

```bash
sudo modprobe usbmon
sudo tcpdump -i usbmonN -s 0 -w raw.pcap        # N is the bus number
```

Turn the device back on and scan. Then extract the conversation:

```bash
tshark -r raw.pcap -Y 'usb.device_address == D && usb.transfer_type == 3 && usb.capdata' \
    -T fields -e frame.time_relative -e usb.endpoint_address -e usb.capdata
```

`D` is the device's address, which changes on every reconnection. The `3` selects the *bulk* transfers. The output has time, channel and bytes: it is the raw material for everything.

Record one action per file and change one variable at a time:

- [ ] Power on the device and do the first scan
- [ ] Repeat the same one, without changing anything
- [ ] Repeat the same one, after reconnecting the cable (we did not, and we missed it)
- [ ] Color and grayscale
- [ ] Another top, another height
- [ ] Each resolution
- [ ] Cancel halfway
- [ ] Buttons, if the official program uses them

Also keep the final image of each one. It is the answer key.

> **Beware of what the recording carries.** It may contain what you typed on the keyboard, the serial number, the manufacturer's firmware and the image of the sheet. Do not publish it.

**Move on when** the readings have content. If the large ones come back empty, as ours did, go ahead anyway: in step 6 your driver recovers them.

### 4. Decipher

In this order, from the easiest to the hardest:

1. **The shape.** What is an opcode, what is an "ok", what comes next.
2. **The state.** Which query repeats, and which responses it has.
3. **The fixed.** What does not change in any recording.
4. **The variable.** For each byte that changes, find the calculation involving width, height, top or resolution.
5. **The rest.** Mark it as unknown and repeat it as it was seen.

Clues that paid off here: powers of 2 (block limits), 1200 (steps per inch), integers with the lowest byte first, and checksums at the end of large uploads. You can recognize a firmware by comparing the large uploads with the files installed by the official program.

Label every finding, without exception:

- **Confirmed:** it is in the recording.
- **Deduced:** the math matches, the interpretation is yours.
- **Hypothesis:** it came from another model or from a guess.

**Move on when** the calculations reproduce all the recordings, not just one.

### 5. Build the emulator before the driver

A program that plays the role of the scanner: it accepts only the recorded bytes, in the recorded order, and returns the recorded responses. Extract its data directly from the recording, by a path separate from the one that feeds the driver.

Also test what should fail: a wrong response, a short block, a scanner that is never ready, a different model.

**Move on when** the driver passes byte by byte and stops at every provoked error.

### 6. Replay on the device

Start with what moves nothing: identification, status, firmware. Then, the smallest recorded strip.

- A time limit on every exchange.
- A stop at the first error, with the command and the response in the message.
- Someone nearby, ready to pull the cable if there is noise.
- All the readings saved to a file.

Expect a stop caused by too much strictness. If a response differs from the recorded one, find out whether it is a measurement or an error before accepting it.

**Move on when** the strip finishes and the carriage returns to the start.

### 7. Assemble the image and correct the light

Compare the raw line with the answer key. Test, in this order: interleaved bytes, swapped or rotated halves, margin, color order, tone curve. Use correlation, which tolerates differences in brightness.

For the light correction, use the official program's tables at first. They only work for the device that generated them. Then find the calculation with your own readings: plot each part of the table against the dark and against the white, and look for straight lines.

**Move on when** a colorful sheet comes out with the right colors and no stripes, using your own table.

### 8. Generalize in short steps

Replace recorded values with calculated ones, one at a time. Limit the motor to the glass area in the code itself. For each new resolution: emulator, strip, page.

**Move on when** cancelling halfway and scanning again works. It is the test that comes closest to real life.

### 9. Deliver it to the programs

On Linux, a SANE backend serves simple-scan, `scanimage` and others. Stumbles that the SANE code taught us to avoid:

- The loader looks for functions with the backend's name, such as `sane_v39ii_init`, and not just `sane_init`.
- `sane_cancel` can be called from inside a signal handler. There, only set a variable.
- Prefer a list of resolutions to a continuous range.
- Do not let a Rust `panic` cross over into the C program.

The full list is in [plan.md](plan.md#sane-rules-for-the-backend).

## Ten rules we take with us

1. The device beats the document.
2. Change one thing at a time.
3. Do not send a command you have not seen or cannot justify.
4. Separate the proven from the deduced, in writing.
5. Stop at the first error.
6. Test on 15 mm before testing on 297.
7. Measure in a lossless format.
8. Show the progress. Slow and frozen look the same.
9. Do not publish firmware, recordings or serial numbers.
10. Write down what did not work. Someone will try again, maybe you.

---

# What is proven and what is not

As of December 24, 2026.

**Proven on the real scanner:**

- Detection without `sudo` and the firmware upload.
- Full page in color at 300, 600, 1200 and 2400 dpi from the command line, and at 300 dpi through simple-scan.
- Full page in grayscale at 300 dpi, through SANE. 10 mm strips in grayscale at 600 and 1200.
- Our own light correction, the order of the colors and the alignment between them.
- Cancelling halfway in simple-scan and scanning again.
- The carriage returning after the cable is pulled, observed once.
- Scanning from the app.
- The `.deb` package of version 0.1.0: installed on Ubuntu 26.04 and used to scan.
- The four buttons. PDF, E-mail and Start worked in the app. For Copy, what was tested was the notice that existed before printing was added.

**Passed only in the emulated, simulated or virtual environment:**

- Grayscale at 2400 dpi, which is read in color and converted.
- The new Ctrl+C of the command line.
- Pages at 1200 and 2400 dpi with image adjustments and OCR, in the app.
- Printing with the Copy button, tested on a virtual printer, never on paper.

**Implemented, with no test on record with the scanner:**

- More than 300 dpi through simple-scan.
- Sending the firmware five times in a row, a criterion of milestone 3.

**Deduced or unknown:**

- The 8 bytes at the end of each block.
- What the response to `1E 87` measures.
- What two of the calibration passes and part of the memory reads are for. The driver repeats them.
- The tone curve, fitted on a single line.
- The cause of a very thin vertical line at 2400 dpi, probably a seam in the sensor.
- Why 4800 dpi was refused.

All the real tests were done on **a single device**, on a computer running Ubuntu 26.04. If you have a V39 II, your result, good or bad, is new information.

# To go deeper

| Subject | Where |
|---|---|
| The code, file by file, for Rust learners | [code-guide.md](code-guide.md) |
| Commands, states and calculations | [protocol.md](protocol.md) |
| USB data and the data sheet's mistakes | [hardware-and-protocol.md](hardware-and-protocol.md) |
| Installing Epson's program and recording | [usb-capture.md](usb-capture.md) |
| Milestones, technical decisions and SANE rules | [plan.md](plan.md) |
| The recorded recipes | [`crates/v39ii-core/recipes`](../crates/v39ii-core/recipes) |
| The emulated scanner | [`protocol_tests.rs`](../crates/v39ii-core/src/protocol_tests.rs) |
