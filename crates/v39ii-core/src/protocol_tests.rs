#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::VecDeque;
use std::io::Read;

use super::*;
use crate::image::{luma, tone_curve};
use crate::plan::{
    COLOR_300, COLOR_600, COLOR_1200, COLOR_2400, GRAY_300, GRAY_600, GRAY_1200, Source,
};
use crate::{ColorMode, ImageSize, stream};

/// Uma digitalização gravada, com os bytes tirados direto do pcap. É outra fonte
/// que não o roteiro: se um dos dois estiver errado, o teste falha.
struct Recording {
    source: &'static Source,
    /// O que a imagem pede; pode ser cinza a partir de uma leitura em cor.
    mode: ColorMode,
    top_line: usize,
    lines: usize,
    wire: &'static str,
    table: &'static [u8],
}

const GRAY: Recording = Recording {
    source: &GRAY_300,
    mode: ColorMode::Gray,
    top_line: 0,
    lines: 708,
    wire: include_str!("../testdata/cinza300-cabo.txt"),
    table: include_bytes!("../testdata/cinza300-tabela.dat"),
};
const COLOR: Recording = Recording {
    source: &COLOR_300,
    mode: ColorMode::Color,
    top_line: 1574,
    lines: 1810,
    wire: include_str!("../testdata/cor300-topo100-cabo.txt"),
    table: include_bytes!("../testdata/cor300-topo100-tabela.dat"),
};

const COLOR_AT_600: Recording = Recording {
    source: &COLOR_600,
    mode: ColorMode::Color,
    top_line: 0,
    lines: 236,
    wire: include_str!("../testdata/cor600-cabo.txt"),
    table: include_bytes!("../testdata/cor600-tabela.dat"),
};
const GRAY_AT_600: Recording = Recording {
    source: &GRAY_600,
    mode: ColorMode::Gray,
    top_line: 0,
    lines: 118,
    wire: include_str!("../testdata/cinza600-cabo.txt"),
    table: include_bytes!("../testdata/cinza600-tabela.dat"),
};
const COLOR_AT_1200: Recording = Recording {
    source: &COLOR_1200,
    mode: ColorMode::Color,
    top_line: 0,
    lines: 236,
    wire: include_str!("../testdata/cor1200-cabo.txt"),
    table: include_bytes!("../testdata/cor1200-tabela.dat"),
};
const GRAY_AT_1200: Recording = Recording {
    source: &GRAY_1200,
    mode: ColorMode::Gray,
    top_line: 0,
    lines: 236,
    wire: include_str!("../testdata/cinza1200-cabo.txt"),
    table: include_bytes!("../testdata/cinza1200-tabela.dat"),
};
const COLOR_AT_2400: Recording = Recording {
    source: &COLOR_2400,
    mode: ColorMode::Color,
    top_line: 0,
    lines: 472,
    wire: include_str!("../testdata/cor2400-cabo.txt"),
    table: include_bytes!("../testdata/cor2400-tabela.dat"),
};
/// Cinza a 2400 dpi: os mesmos comandos, com a cor convertida no computador.
const GRAY_AT_2400: Recording = Recording {
    mode: ColorMode::Gray,
    ..COLOR_AT_2400
};

#[derive(Debug, Clone)]
enum Wire {
    Host(Vec<u8>),
    Scanner(Vec<u8>),
}

/// Scanner emulado: só aceita os bytes gravados, na ordem gravada, e só quando
/// está pronto.
struct Emulator {
    script: VecDeque<Wire>,
    /// Estados a devolver antes de voltar ao normal.
    pending_states: VecDeque<u8>,
    resting_state: u8,
    reading_state: bool,
    writes: usize,
}

impl Emulator {
    fn new(script: Vec<Wire>) -> Self {
        Self {
            script: script.into(),
            pending_states: VecDeque::new(),
            resting_state: 0x18,
            reading_state: false,
            writes: 0,
        }
    }
}

impl Transport for Emulator {
    fn write(&mut self, data: &[u8], _: Duration) -> Result<(), Error> {
        self.writes += 1;
        if data == STATUS {
            self.reading_state = true;
            return Ok(());
        }
        assert!(
            self.pending_states.is_empty(),
            "comando com o carro ocupado"
        );
        match self.script.pop_front() {
            Some(Wire::Host(expected)) => assert_eq!(preview(data), preview(&expected)),
            other => panic!("envio fora de hora: {} em vez de {other:?}", preview(data)),
        }
        if data == MOVE {
            self.pending_states = [0x58, 0x58].into();
        }
        if data == [0x80] {
            self.resting_state = 0x18;
            self.pending_states = [0x1A, 0x5A, 0x1A].into();
        }
        Ok(())
    }

    fn read(&mut self, max: usize, _: Duration) -> Result<Vec<u8>, Error> {
        if std::mem::take(&mut self.reading_state) {
            let state = self.pending_states.pop_front();
            return Ok(vec![state.unwrap_or(self.resting_state), 0]);
        }
        match self.script.pop_front() {
            Some(Wire::Scanner(data)) => {
                assert!(data.len() <= max, "{} bytes, pedidos {max}", data.len());
                Ok(data)
            }
            other => panic!("leitura fora de hora: {other:?}"),
        }
    }
}

fn protocol(script: Vec<Wire>) -> Protocol<Emulator> {
    Protocol {
        transport: Emulator::new(script),
        timing: Timing {
            transfer: Duration::ZERO,
            finish: Duration::ZERO,
            ready: Duration::from_secs(5),
            poll: Duration::ZERO,
            after_firmware: Duration::ZERO,
            after_move: Duration::ZERO,
        },
    }
}

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

impl Recording {
    fn plan(&self) -> ScanPlan {
        ScanPlan {
            source: self.source,
            top_line: self.top_line,
            lines: self.lines,
        }
    }

    fn size(&self) -> ImageSize {
        let width = 2480 * self.source.dpi / 300;
        ImageSize {
            width,
            height: self.lines * self.source.dpi / self.source.lpi,
            bytes_per_line: width * self.mode.bytes_per_pixel(),
        }
    }

    fn assembler(&self) -> Assembler {
        Assembler::new(self.source, self.mode, self.source.dpi, 0, self.size())
    }

    /// A gravação como eventos. As leituras que o usbmon perdeu são refeitas: a
    /// escura e a branca de modo que a calibração chegue à tabela da Epson, e a
    /// imagem com um padrão conhecido.
    fn script(&self) -> Vec<Wire> {
        let planes = self.source.mode.bytes_per_pixel();
        let width = self.source.width;
        // Antes das leituras do sensor já se sabe os níveis finais.
        let levels: Vec<u16> = self
            .wire
            .lines()
            .collect::<Vec<_>>()
            .windows(3)
            .filter(|lines| lines[0] == "> 1e42")
            .map(|lines| hex(&lines[2][2..]))
            .next_back()
            .unwrap()
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        let dark: Vec<u16> = (0..width)
            .map(|x| levels[3 + x % 2] + u16::from(self.table[2 * x]) * 16)
            .collect();
        // A unidade do ganho está nos parâmetros da imagem, o último `1e41`.
        let windows = self.wire.lines().collect::<Vec<_>>();
        let window = windows
            .windows(3)
            .filter(|lines| lines[0] == "> 1e41")
            .map(|lines| hex(&lines[2][2..]))
            .next_back()
            .unwrap();
        let unit = if window[15] == 0x74 { 128 } else { 64 };
        let white = (0..width * planes).map(|i| {
            let gain = u16::from(self.table[2 * i + 1]);
            dark[i % width] + levels[i / width] + gain * unit
        });
        let as_block = |line: Vec<u16>| {
            line.into_iter()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>()
        };
        let white = as_block(white.collect());
        let dark = as_block(dark.repeat(planes));

        // Os parâmetros de cada leitura dizem para que ela serve.
        let mut last_window: Vec<u8> = Vec::new();
        let mut raw_line = 0;
        let mut script = Vec::new();
        for line in self.wire.lines() {
            let Some((direction, content)) = line.split_once(' ').filter(|p| p.0 != "#") else {
                continue;
            };
            if direction == ">" {
                let bytes = if content == "tabela" {
                    self.table.to_vec()
                } else {
                    hex(content)
                };
                // Só os parâmetros de `1e41` têm 22 bytes.
                if bytes.len() == 22 {
                    last_window.clone_from(&bytes);
                }
                script.push(Wire::Host(bytes));
                continue;
            }
            let Some(len) = content.strip_prefix("len ") else {
                script.push(Wire::Scanner(hex(content)));
                continue;
            };
            let len: usize = len.parse().unwrap();
            let mut block = Vec::with_capacity(len);
            if last_window.get(11..13) == Some(&[0x80, 0x80]) {
                while block.len() + 8 < len {
                    block.extend((0..planes).flat_map(|plane| self.scrambled(plane, raw_line)));
                    raw_line += 1;
                }
                block.extend([0xEE; 8]);
            } else if len > 60_000 && last_window.get(16..18) == Some(&[0x80, 0x80])
                || len > 60_000 && last_window[4] > 4 && last_window[11] == 0
            {
                let line = if last_window[17] == 0x80 {
                    &white
                } else {
                    &dark
                };
                block = line.repeat((len - 8) / line.len());
                block.extend([0xEE; 8]);
            }
            block.resize(len, 0);
            script.push(Wire::Scanner(block));
        }
        assert_eq!(raw_line, self.lines);
        script
    }

    /// Uma linha como o sensor manda: metades alternadas e a direita girada.
    fn scrambled(&self, plane: usize, raw_line: usize) -> Vec<u8> {
        let row = raw_line * self.source.dpi / self.source.lpi;
        let (half, rotation, margin): (usize, usize, usize) = match self.source.dpi {
            300 => (1296, 216, 16),
            600 => (2592, 432, 32),
            1200 => (5184, 864, 64),
            _ => (10_368, 1728, 128),
        };
        (0..half)
            .flat_map(|i| {
                let right = half + (i + half - rotation) % half;
                [i, right].map(|sensor| match sensor.checked_sub(margin) {
                    Some(x) if x < self.size().width => self.pattern(x, plane, row),
                    _ => 255,
                })
            })
            .collect()
    }

    /// Brilho do pixel `x`. Em cor, as linhas cruas cruzam as da imagem, então o
    /// padrão só muda na horizontal.
    fn pattern(&self, x: usize, plane: usize, row: usize) -> u8 {
        let row = if self.source.mode == ColorMode::Gray {
            row
        } else {
            0
        };
        u8::try_from((x / 11 + row + plane * 80) % 251).unwrap()
    }
}

/// Digitaliza e devolve a imagem, sem os eventos de diagnóstico.
fn scan(protocol: &mut Protocol<Emulator>, recording: &Recording) -> Result<Vec<u8>, Error> {
    let mut image = Vec::new();
    protocol.scan(&recording.plan(), &mut recording.assembler(), |event| {
        if let Event::Rows(rows) = event {
            image.extend_from_slice(rows);
        }
    })?;
    Ok(image)
}

fn check_image(recording: &Recording, image: &[u8]) {
    let (size, planes) = (recording.size(), recording.mode.bytes_per_pixel());
    let tones = tone_curve();
    assert_eq!(image.len(), size.bytes_per_line * size.height);
    for (index, &value) in image.iter().enumerate() {
        let (row, column) = (index / size.bytes_per_line, index % size.bytes_per_line);
        let tone = |plane| tones[usize::from(recording.pattern(column / planes, plane, row))];
        let expected = if planes == recording.source.mode.bytes_per_pixel() {
            tone(column % planes)
        } else {
            luma([0, 1, 2].map(tone))
        };
        assert_eq!(value, expected, "linha {row}, byte {column}");
    }
}

fn replays_byte_by_byte(recording: &Recording) {
    let mut protocol = protocol(recording.script());
    let image = scan(&mut protocol, recording).unwrap();
    assert!(protocol.transport.script.is_empty(), "sobrou gravação");
    check_image(recording, &image);
}

#[test]
fn replays_gray_300() {
    replays_byte_by_byte(&GRAY);
}

#[test]
fn replays_color_300() {
    replays_byte_by_byte(&COLOR);
}

#[test]
fn replays_gray_600() {
    replays_byte_by_byte(&GRAY_AT_600);
}

#[test]
fn replays_color_600() {
    replays_byte_by_byte(&COLOR_AT_600);
}

#[test]
fn replays_gray_1200() {
    replays_byte_by_byte(&GRAY_AT_1200);
}

#[test]
fn replays_color_1200() {
    replays_byte_by_byte(&COLOR_AT_1200);
}

#[test]
fn replays_color_2400() {
    replays_byte_by_byte(&COLOR_AT_2400);
}

#[test]
fn replays_gray_2400_from_color() {
    replays_byte_by_byte(&GRAY_AT_2400);
}

/// Troca as respostas iguais a `recorded` por `new`.
fn change_replies(script: &mut [Wire], recorded: &str, new: &str) {
    let mut found = false;
    for event in script {
        if matches!(event, Wire::Scanner(data) if *data == hex(recorded)) {
            *event = Wire::Scanner(hex(new));
            found = true;
        }
    }
    assert!(found, "{recorded} não está na gravação");
}

#[test]
fn accepts_measures_that_differ_from_the_recording() {
    let mut script = GRAY.script();
    // Valores vistos no primeiro teste no scanner real, em 2026-12-23.
    change_replies(&mut script, "0100f4ffe8ff", "0100f8ffe7ff");
    change_replies(&mut script, "1c030000", "77777777");
    change_replies(&mut script, "e6000000", "e7000000");
    let mut different = Vec::new();
    protocol(script)
        .scan(&GRAY.plan(), &mut GRAY.assembler(), |event| {
            if let Event::Reading(r) = event
                && r.recorded.is_some_and(|recorded| recorded != r.data)
            {
                different.push(r.line);
            }
        })
        .unwrap();
    assert_eq!(different, [15, 17, 21, 32, 165, 219]);
}

#[test]
fn refuses_another_model_and_a_different_state_before_moving() {
    for (recorded, new) in [
        (
            "4550534f4e20202050657266656374696f6e205633394949312e3030",
            "4550534f4e20202050657266656374696f6e2056333920312e303020",
        ),
        ("58000000", "28000000"),
    ] {
        let mut script = GRAY.script();
        change_replies(&mut script, recorded, new);
        let error = scan(&mut protocol(script), &GRAY).unwrap_err();
        assert!(matches!(error, Error::UnexpectedReply { .. }), "{error}");
    }
}

#[test]
fn stops_sending_after_an_unexpected_reply() {
    let recorded = GRAY.script();
    let replies: Vec<_> = (0..recorded.len())
        .filter(|&i| matches!(&recorded[i], Wire::Scanner(data) if data == &[ACK]))
        .collect();
    for &index in replies.iter().step_by(23) {
        let mut script = recorded.clone();
        script[index] = Wire::Scanner(vec![0x15]);
        let mut protocol = protocol(script);
        let error = scan(&mut protocol, &GRAY).unwrap_err();
        assert!(matches!(error, Error::UnexpectedReply { .. }), "{error}");
        // Nada foi trocado depois da resposta estranha.
        assert_eq!(protocol.transport.script.len(), recorded.len() - index - 1);
    }
}

#[test]
fn a_dark_sensor_stops_before_the_motor() {
    let mut script = GRAY.script();
    for event in &mut script {
        if let Wire::Scanner(data) = event
            && data.len() > 200_000
        {
            data.fill(0);
        }
    }
    let error = scan(&mut protocol(script), &GRAY).unwrap_err();
    assert!(matches!(error, Error::Calibration(_)), "{error}");
}

#[test]
fn a_short_block_is_an_error() {
    let mut script = GRAY.script();
    for event in &mut script {
        if let Wire::Scanner(data) = event
            && data.len() == 261_800
        {
            data.truncate(512);
            break;
        }
    }
    let error = scan(&mut protocol(script), &GRAY).unwrap_err();
    assert!(error.to_string().contains("261800 bytes"), "{error}");
}

/// Emulador que avisa quando a gravação foi consumida até o fim.
struct Tracked(Emulator, std::sync::Arc<std::sync::atomic::AtomicBool>);

impl Transport for Tracked {
    fn write(&mut self, data: &[u8], timeout: Duration) -> Result<(), Error> {
        self.0.write(data, timeout)
    }

    fn read(&mut self, max: usize, timeout: Duration) -> Result<Vec<u8>, Error> {
        let result = self.0.read(max, timeout);
        let finished = self.0.script.is_empty();
        self.1.store(finished, std::sync::atomic::Ordering::SeqCst);
        result
    }
}

#[test]
fn the_stream_delivers_the_image_and_a_cancel_still_parks_the_scanner() {
    for cancel in [false, true] {
        let parked = std::sync::Arc::default();
        let Protocol { transport, timing } = protocol(COLOR.script());
        let size = COLOR.size();
        let (stream, worker) = stream::start(
            Protocol {
                transport: Tracked(transport, std::sync::Arc::clone(&parked)),
                timing,
            },
            fake_firmware(),
            COLOR.plan(),
            COLOR.assembler(),
            size.bytes_per_line * size.height,
            stream::MAX_PENDING,
        );
        let mut stream = stream.wait_image().unwrap();
        let mut image = Vec::new();
        if cancel {
            stream.read_exact(&mut [0; 1000]).unwrap();
        } else {
            stream.read_to_end(&mut image).unwrap();
            check_image(&COLOR, &image);
        }
        drop(stream);
        worker.join().unwrap();
        assert!(parked.load(std::sync::atomic::Ordering::SeqCst));
    }
}

/// Um programa que para de ler perde a imagem, mas não prende o scanner no meio.
#[test]
fn a_stalled_reader_gets_an_error_and_the_scanner_parks() {
    let parked = std::sync::Arc::default();
    let Protocol { transport, timing } = protocol(COLOR.script());
    let size = COLOR.size();
    let (stream, worker) = stream::start(
        Protocol {
            transport: Tracked(transport, std::sync::Arc::clone(&parked)),
            timing,
        },
        fake_firmware(),
        COLOR.plan(),
        COLOR.assembler(),
        size.bytes_per_line * size.height,
        1_000_000,
    );
    worker.join().unwrap();
    assert!(parked.load(std::sync::atomic::Ordering::SeqCst));
    let mut image = Vec::new();
    let error = stream
        .wait_image()
        .unwrap()
        .read_to_end(&mut image)
        .unwrap_err();
    assert!(error.to_string().contains("demorou"), "{error}");
    assert!(image.len() <= 1_000_000);
}

#[test]
fn a_failure_in_the_middle_reaches_the_reader() {
    let mut script = GRAY.script();
    script.truncate(script.len() - 5);
    script.push(Wire::Scanner(vec![0; 3]));
    let Protocol { transport, timing } = protocol(script);
    let (stream, worker) = stream::start(
        Protocol { transport, timing },
        fake_firmware(),
        GRAY.plan(),
        GRAY.assembler(),
        GRAY.size().bytes_per_line * GRAY.size().height,
        stream::MAX_PENDING,
    );
    let result = stream.wait_image().unwrap().read_to_end(&mut Vec::new());
    assert!(result.is_err());
    worker.join().unwrap();
}

fn fake_firmware() -> Firmware {
    Firmware {
        header: vec![1, 0, 1, 0],
        body: (0..65_536_u32).map(|i| (i % 253) as u8).collect(),
    }
}

/// Troca gravada na primeira digitalização, com o firmware trocado por um falso.
fn upload_script(firmware: &Firmware) -> Vec<Wire> {
    let ok = || Wire::Scanner(vec![ACK]);
    let sum = firmware.body.iter().map(|b| u32::from(*b)).sum::<u32>() % 256;
    vec![
        Wire::Host(vec![0x1B, 0x06]),
        ok(),
        Wire::Host(firmware.header.clone()),
        Wire::Host(firmware.body.clone()),
        Wire::Host(vec![u8::try_from(sum).unwrap()]),
        ok(),
        Wire::Host(vec![0x1B, 0x16]),
        ok(),
        Wire::Host(vec![0x80]),
        ok(),
    ]
}

#[test]
fn uploads_the_firmware_only_when_missing() {
    let firmware = fake_firmware();
    let mut protocol = protocol(upload_script(&firmware));
    protocol.transport.resting_state = 0x08;
    assert!(protocol.start(&firmware).unwrap());
    assert!(protocol.transport.script.is_empty());

    let before = protocol.transport.writes;
    assert!(!protocol.start(&firmware).unwrap());
    assert_eq!(protocol.transport.writes, before + 2, "só duas consultas");
}

#[test]
fn gives_up_when_never_ready_or_in_an_unknown_state() {
    let mut protocol = protocol(Vec::new());
    protocol.timing.ready = Duration::from_millis(5);
    protocol.transport.resting_state = 0x58;
    let error = protocol.start(&fake_firmware()).unwrap_err();
    assert!(matches!(error, Error::Timeout { .. }), "{error}");

    protocol.transport.resting_state = 0x01;
    let error = protocol.start(&fake_firmware()).unwrap_err();
    assert!(matches!(error, Error::UnexpectedReply { .. }), "{error}");
}

#[test]
fn idle_queries_return_changed_bytes_and_stop_when_not_ready() {
    let script = vec![
        Wire::Host(vec![0x1E, 0x65]),
        Wire::Scanner(vec![0x01]),
        Wire::Host(vec![0x1E, 0x9F]),
        Wire::Scanner(vec![0x00]),
        Wire::Host(vec![0x1E, 0x53]),
        Wire::Scanner(vec![0x00; 42]),
    ];
    let mut scanner = protocol(script);
    let replies = scanner.idle_replies().unwrap();
    assert_eq!(replies.len(), 4);
    assert_eq!(
        (replies[1].query, &replies[1].data[..]),
        ("1e 65", &[1][..])
    );
    assert!(scanner.transport.script.is_empty());

    // Um estado desconhecido é mostrado, e nenhuma outra consulta sai.
    scanner.transport.resting_state = 0x38;
    let replies = scanner.idle_replies().unwrap();
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].data, [0x38, 0x00]);
}
