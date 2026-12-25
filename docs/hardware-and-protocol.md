**English** · [🇧🇷 Português](hardware-e-protocolo.md)

# V39 II hardware and protocol

As of 2026-12-23. What is already known about the protocol on the cable is in [protocol.md](protocol.md). The open source code of Epson Scan 2 identifies the model, but the part that talks to the scanner is the closed `es2intif` plugin.

## USB, confirmed on the real device

| Field | Value |
|---|---|
| ID | `04b8:013f` (the older V39 is `04b8:013d`) |
| Speed | USB 2.0 High Speed |
| bcdDevice | 1.00 |
| Class | `ff/ff/ff`, vendor specific |
| Configuration | 1, up to 500 mA from the bus |
| Interface | 0, alternate setting 0 |
| Bulk IN | `0x81`, 512 bytes |
| Bulk OUT | `0x02`, 512 bytes |

There is no interrupt endpoint. The state of the 4 buttons is queried with a command.

## Corrections to the original data sheet

The project started from a data sheet that has mistakes. If it turns up again, these are the right facts:

| Item | The sheet says | What is correct |
|---|---|---|
| Protocol | ESC/I-2 | classic ESC/I, and only between Epson Scan 2 and the plugin |
| Firmware | similar to `esfw010c.bin` | `esfw0282.bin` |
| Buttons | USB interrupt | that endpoint does not exist |
| 12,800 dpi | device resolution | interpolation on the computer; the scanner receives at most 4800 |
| udev rule | prefix `99-` and `MODE="0666"` | prefix between 60 and 73, with `uaccess` and without `0666` |

## Epson Scan 2, as read in the open source code

Source: an [unofficial mirror of version 6.7.63.0](https://github.com/mfeldheim/epsonscan2/tree/301c366f73a4bd648c07cce9c8730ee92f2bef92). Newer versions were not compared.

- The internal model is `ES0283` ([ES0283.json](https://github.com/mfeldheim/epsonscan2/blob/301c366f73a4bd648c07cce9c8730ee92f2bef92/Resources/Models/ES0283/WW/ES0283.json)).
- The core runs `es2intif`, reads the TCP port it prints and connects on localhost ([ipcInterfaceImpl.cpp](https://github.com/mfeldheim/epsonscan2/blob/301c366f73a4bd648c07cce9c8730ee92f2bef92/src/ES2Command/Src/Interface/ipc/ipcInterfaceImpl.cpp#L218-L298)).
- The ESC/I commands of that conversation are in [ESCICommand.h](https://github.com/mfeldheim/epsonscan2/blob/301c366f73a4bd648c07cce9c8730ee92f2bef92/src/ES2Command/Src/Command/ESCI/ESCICommand.h#L53-L88). **Do not send them directly to the scanner.**
- Resolutions requested from the plugin: 300, 600, 1200, 2400 and 4800 dpi. In color, up to 300 dpi, the vertical table asks for 400; the reason is not documented.
- On Linux, it does not query the V39 II buttons.

## Firmware

The scanner needs to receive the firmware every time it is powered on, as the recording showed. The upload is described in [protocol.md](protocol.md). The file `esfw0282.bin` comes in Epson's official package. The scanner's owner extracts it on their own machine, and it never goes into the repository.

## What is still to be found out

The first capture covers the firmware upload, 300 dpi in color (twice) and in grayscale, 300 dpi with the top at 10 cm, and 600 dpi in color. The second covers 1200 and 2400 dpi, grayscale at 600 and 1200, and the cancellation.

| Gap | Capture needed |
|---|---|
| The scanner's error response | Not seen in any capture yet |
| 4800 dpi | Epson Scan 2 refused a width of 210 mm. Try a narrower area |

## A lead from the older V39

The [makkara/epson-v39](https://github.com/makkara/epson-v39) project (GPL-2+) documents the older V39. Its author reports that both firmwares use the same USB commands, plus a new one, with a different sensor and analog circuit. None of this was tested on the V39 II.

Part of that documentation came from analyzing Epson binaries. On 2026-12-25, the project owner authorized consulting it to find the buttons command. Any other use needs a new authorization.

That is how we got to `1E 85`, confirmed on the real V39 II on 2026-12-25. The codes are in [protocol.md](protocol.md). `1B 03`, `1E 65`, `1E 9F` and `1E 53` do not change with the buttons.
