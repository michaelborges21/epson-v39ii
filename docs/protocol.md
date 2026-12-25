**English** · [🇧🇷 Português](protocolo.md)

# The protocol on the cable

Read from a recording of Epson Scan 2 6.7.80.0 talking to a real V39 II, on 2026-12-23. The complete recipes for 300 dpi, in grayscale and color, and those for 600, 1200 and 2400 dpi are in `crates/v39ii-core/recipes`, with the time of each command.

- **[C]** confirmed: it is in the recording.
- **[D]** deduced: the math matches the recording, but the interpretation is ours.

The code was checked byte by byte against the recording and, on 2026-12-23, scanned the 300 dpi grayscale strip on the real scanner. It then scanned the full page in color, with its own calibration.

## Transport [C]

Bulk OUT `0x02` and bulk IN `0x81`, with little-endian integers. `06` is the scanner's "ok". Each command has 2 bytes and follows one of these forms:

| Form | Exchange | Commands |
|---|---|---|
| Query | opcode, response | `1B 03`, `1B 13`, `1E 47`, `1E 53`, `1E 65`, `1E 92`, `1E 9F`, `1E 85` (buttons only) |
| Action | opcode, `06` | `1B 40`, `1E 05` |
| Setting | opcode, `06`, parameters, `06` | all the others |
| Query with parameter | opcode, `06`, parameters, response | `1E 83`, `1B 25`, `1E 87`, `1E 08` |
| `1E E4` | opcode, `06`, parameters, `06`, response | only this one |
| Memory write, `1E 84` | opcode, `06`, header, data, `06` | only this one |

Header of `1E 83` and `1E 84`: type u8, `00`, address u32, size u32.

## Status: `1B 03` [C]

| Response | When it appeared |
|---|---|
| `08 00` | no firmware |
| `1A 00`, `5A 00` | starting up after the firmware |
| `18 00` | ready |
| `58 00` | busy |

The driver waits for `18 00` before moving on and treats any other value as an error.

## Buttons: `1E 85`

This one is not in the recordings. It came from the documentation of the older V39 and was confirmed on the real V39 II on 2026-12-25. It returns one byte, and it never moved the carriage:

| Response | Button, from left to right |
|---|---|
| `00` | none |
| `04` | PDF |
| `03` | E-mail |
| `02` | Copy |
| `01` | Start |

On the older V39, the scanner keeps the last press until the next query. This was not tested on the V39 II, so the app asks every 250 ms.

## Firmware [C]

`esfw0282.bin`: 65,793 bytes, SHA-256 `a5b7116dc25f49962354261f7504f944d855723eff954b9d16ab2796e8c9eb64`. It belongs to Epson and does not go into the repository.

```
> 1B 06            < 06
> file[0x4C..0x50]
> file[0x100..0x10100]        (65,536 bytes, in a single write)
> sum of those bytes, modulo 256
                   < 06
> 1B 16            < 06
> 80               < 06
```

The next query took 2.7 s, and the "ready" came 9 s after the upload. If the initial status is already `18 00`, nothing is uploaded.

## Scanning

The order is in the recipe. In short [C]:

1. Three identity curves in memory, and identification (`1B 13`).
2. Sensor (`1E 31`) and LED (`1E 22`) settings, with short readings.
3. Dark reading, two passes with other LEDs, 4 memory reads and a white pass.
4. Correction table: `1E 84`, type `06`, at `0x02012000`.
5. Position (`1E 01` and `1E 05`), image parameters and reading (`1E 47`).
6. `1B 40` at the end. The "ok" takes 1.2 s; that is probably the carriage returning [D].

The memory reads in step 3 use type `0B`: 16 bytes at `0x00040000`, then 64 KiB blocks. In grayscale, all four come from `0x00320000`. In color, there are 17 at 300 dpi, between `0x00040000` and `0x00070000`, and 20 at 600, between `0x00070000` and `0x000D0000`, out of order.

The five scans were recorded without power cycling the scanner, so a response that is the same in all five may still change from one power-on to the next. That was the case with `1E 87`: `01 00 F4 FF E8 FF` in the recording and `01 00 F8 FF E7 FF` in the driver's first test. They look like -12 and -24, then -8 and -25 [D]. We do not know what they measure, or whether Epson Scan 2 changes any command because of them.

In the recipe, `<~` marks the responses that may vary: the counter (`1E E4` with `05`), the calibration key, `1E 87`, `1E 92`, `1E 08`, the first `1B 25` and the header at `0x00040000`. The driver checks their size, stores the value and warns if it changed. The others must be identical, including the model and the `1B 25` that comes before the move to the top of the area.

## Values per mode

Everything in this table is [C]. Grayscale at 2400 dpi is not in it because it was not recorded: the driver reads in color and converts on the computer.

| | 300 color | 300 gray | 600 color | 600 gray | 1200 color | 1200 gray | 2400 color |
|---|---|---|---|---|---|---|---|
| Raw pixels per line | 2592 | 2592 | 5184 | 5184 | 10368 | 10368 | 20736 |
| Lines per inch | 400 | 1200 | 600 | 600 | 1200 | 1200 | 2400 |
| Lines per block | 33 | 101 | 16 | 50 | 8 | 25 | 4 |
| Motor mode during the image | `0B` | `0B` | `08` | `0A` | `05` | `06` | `03` |
| Steps to the glass | 63 | 63 | 63 | 63 | 172 | 172 | 172 |

- Lines per block = integer part of `262144 / bytes per line`. Each block ends with 8 bytes of unknown meaning. [D]
- Steps during the image = lines x 1200 / lines per inch. Checked with heights of 15 and 115 mm. [D]
- Steps to the top = top in 1/1200 of an inch + 63. Checked at 0 and at 100 mm. [D]

## Line format at 300 dpi grayscale [C]

- Even bytes are the left half and odd bytes are the right half, with 1296 pixels each.
- The right half arrives rotated by 216 pixels.
- The image starts at pixel 16. Four raw lines become one.
- The tones are darker than those in Epson's PNG. The driver applies `output = 255 * (raw / 255) ** (1 / 1.25)`, fitted on a single line, with an average error of 3 levels. [D]

In color, the format is the same, with three planes per line: red, green and blue [D]. A book cover with green, red, blue and yellow came out with the right colors. The scanner sends 400 lines per inch, and the driver reduces them to 300 by averaging.

The colors are read one after the other, with the carriage moving, so they come out misaligned. We measured 0.22 of a 300 dpi line between each pair, close to 1/3 of a raw line (0.25). The driver compensates for 1/3 of a raw line. In Epson's PNGs the misalignment is zero. [D] On the real scanner, the same book cover had less misalignment after the correction. That measurement came from a PDF, whose JPEG hides part of the effect: it still has to be repeated in PNG.

On objects away from the glass, such as the background around a book scanned with the lid open, faint vertical stripes appear every 3.56 pixels (0.3 mm). They do not depend on the dark level or on whether the pixel is even or odd. They most likely come from the sensor's row of lenses, out of focus. [D]

## Above 300 dpi

- **Line:** it is the 300 dpi line, enlarged. At 600, 1200 and 2400 dpi, the right half arrives rotated by 432, 864 and 1728 pixels, and the image starts at pixel 32, 64 and 128. [D] Evidence: assembled this way, the correction tables match the 300 dpi one, with a correlation of 0.994 or more in every mode.
- **Checked on the real scanner at 600 dpi, in color:** the 15 mm strip matches the 300 dpi image with an error of 0.02 pixel, and the colors are aligned with an error of up to 0.04 pixel.
- **Checked on the real scanner in 5 and 10 mm strips:** grayscale at 600 and 1200 dpi, and color at 1200 and 2400. All four show the same book with a horizontal difference of up to 0.05 of a 600 dpi pixel, and the vertical offset between them does not grow along the strip. At 1200 dpi, grayscale comes out 0.75 line away from color. At 2400, the colors are aligned with an error of up to 0.08 pixel.
- **2400 dpi:** each motor step is two lines, so the driver rounds the area to an even number of lines. [D]
- **Pace:** about 4.5 MB/s at all these resolutions. A full page in color takes about 25 s at 600 dpi, 1.5 min at 1200 and 6.5 min at 2400. On the real scanner, the 1200 one finished in about 2 min, including calibration, and the image of the 2400 one took 403 s, with 20400 x 28082 pixels. At 2400 dpi, the carriage moves less than 1 mm per second and looks as if it had stopped. [D]
- **4800 dpi:** Epson Scan 2 refused before sending any scan command. It only did the identification and closed with `1B 40`. `scanimage` showed "Document feeder out of documents", which does not explain the cause. The request was 210 mm wide, or 39,685 pixels. Without a recording, the driver does not offer 4800 dpi.

## Cancelling

In the recorded cancellation, Epson Scan 2 sent no specific command: it read the page's 139 blocks to the end and closed with `1B 40`. Our driver does the same. If there is a command that stops the carriage halfway, this recording does not show it. [C]

## Carriage stopped halfway

It happened on 2026-12-24, when the cable was unplugged during a 2400 dpi page. With the cable reconnected and the program run again, the carriage went back to the start without being pushed. The two 15 mm strips scanned right after match the full page, without a single pixel of difference in position. The firmware itself probably takes the carriage to the start at power-on: in the recording, the device answers "busy" at that point. [D]

## Calibration [D]

This calculation was deduced from the readings of the real scanner and from the table Epson computed for it at 300 dpi grayscale. The driver uses it in grayscale and in color.

The sensor readings are u16. `dark` is the average of the 32 lines of the dark reading (line 163 of the recipe). `white` is the average of the brighter half of the 192 lines of the white pass (line 213). One value per pixel, in the raw order of the cable:

```python
black = [dark[0::2].min(), dark[1::2].min()]       # one level per sensor half
low   = (dark - black_of_the_half) // 16
light = white - dark
ref   = light.min()                                # one level per color
unit  = 128 if (light - ref).max() >= 256 * 64 else 64   # the same for all three colors
high  = (light - ref) // unit
table = high * 256 + low                           # u16, sent with 1E 84
```

The `1E 42` of the image carries `ref` for the three colors and then the two black levels, repeated for each color.

Byte 15 of the image's `1E 41` tells the unit: `64` for 64 and `74` for 128. This explains the eleven recorded tables: in the two with `74` (1200 and 2400 dpi in color), the largest `high` is 128, exactly where 256 would no longer fit; in the others, it ranges from 244 to 255.

What supports the calculation:

- `low` follows the dark reading with a correlation of 0.995 and 0.999 (one per half) and a slope of 1/16.
- `high` follows the light with 0.996 and 0.994, and a slope of 1/64.
- In the five recorded tables, the smallest value of each part is 0, as subtracting the minimum requires.
- Recomputed with the new readings, the table fits in 8 bits per part (maximums of 247 and 212; in Epson's, 250 and 214).

What does not match:

- `ref` came out as 37,425, and Epson used 37,977, 1.5% more. The readings are from another power-on of the scanner, so it may be a variation of the light or another way of summarizing the lines.
- On a white sheet, our table would leave slightly stronger stripes than Epson's: a deviation of 0.58 against 0.43 levels out of 240. With the average of all lines it would be 0.69; the brighter half may win because it ignores dust.
- We do not know what the two extra passes are for, nor the memory reads at `0x00320000`, which came back identical all four times. The calculation above does not need them.
- In color, the calculation was checked with real readings: the gain of each color follows the one in Epson's table with a correlation of 0.994 to 0.996, higher than with the other colors. This confirms the three planes in sequence. At 600 dpi, the readings are missing.

## What is missing

- **Full page:** the calculations above come from recordings up to 216 mm from the top. The extrapolation to 297 mm worked on the real scanner.
- **Seam between the sensor parts:** at 2400 dpi, a very thin vertical line appears near pixel 17,152, where two parts of the sensor meet (a multiple of 1728, counting the margin). [D]
- **Errors, 4800 dpi and grayscale at 2400:** not captured yet.
