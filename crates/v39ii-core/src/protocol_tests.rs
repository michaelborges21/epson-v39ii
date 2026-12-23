#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::VecDeque;

use super::*;

/// Bytes que passaram no cabo na digitalização em cinza, tirados direto do pcap.
/// É outra fonte que não o roteiro: se um dos dois estiver errado, o teste falha.
const WIRE: &str = include_str!("../testdata/cinza300-cabo.txt");
const TABLE: &[u8] = include_bytes!("../recipes/cinza300-correcao.dat");

#[derive(Debug, Clone)]
enum Event {
    Host(Vec<u8>),
    Scanner(Vec<u8>),
}

/// Scanner emulado: só aceita os bytes gravados, na ordem gravada, e só quando
/// está pronto.
struct Emulator {
    script: VecDeque<Event>,
    /// Estados a devolver antes de voltar ao normal.
    pending_states: VecDeque<u8>,
    resting_state: u8,
    reading_state: bool,
    writes: usize,
}

impl Emulator {
    fn new(script: Vec<Event>) -> Self {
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
            Some(Event::Host(expected)) => assert_eq!(preview(data), preview(&expected)),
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
            Some(Event::Scanner(data)) => {
                assert!(data.len() <= max, "{} bytes, pedidos {max}", data.len());
                Ok(data)
            }
            other => panic!("leitura fora de hora: {other:?}"),
        }
    }
}

fn protocol(script: Vec<Event>) -> Protocol<Emulator> {
    Protocol {
        transport: Emulator::new(script),
        timing: Timing {
            transfer: Duration::ZERO,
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

/// A gravação como eventos, com a imagem trocada por um padrão conhecido.
fn recorded_scan() -> Vec<Event> {
    let mut raw_line = 0;
    WIRE.lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| match line.split_once(' ').unwrap() {
            (">", "tabela") => Event::Host(TABLE.to_vec()),
            (">", bytes) => Event::Host(hex(bytes)),
            (_, content) => Event::Scanner(match content.strip_prefix("len ") {
                Some(len @ ("261800" | "2600")) => {
                    let lines = (len.parse::<usize>().unwrap() - 8) / 2592;
                    let mut block = Vec::new();
                    for _ in 0..lines {
                        block.extend(scrambled_line(raw_line));
                        raw_line += 1;
                    }
                    block.extend([0xEE; 8]);
                    block
                }
                Some(len) => vec![0; len.parse().unwrap()],
                None => hex(content),
            }),
        })
        .collect()
}

/// Brilho do pixel `x` da linha final `row`.
fn pattern(x: usize, row: usize) -> u8 {
    u8::try_from((x / 11 + row) % 251).unwrap()
}

/// Uma linha como o sensor manda: metades alternadas e a direita girada.
fn scrambled_line(raw_line: usize) -> Vec<u8> {
    (0..1296_usize)
        .flat_map(|i| {
            let right = 1296 + (i + 1296 - 216) % 1296;
            [i, right].map(|sensor| match sensor.checked_sub(16) {
                Some(x) if x < 2480 => pattern(x, raw_line / 4),
                _ => 255,
            })
        })
        .collect()
}

#[test]
fn replays_the_recorded_scan_byte_by_byte() {
    let mut protocol = protocol(recorded_scan());
    let mut readings = Vec::new();
    let image = protocol
        .scan_gray_300(|r| {
            if r.recorded.is_none() {
                readings.push((r.opcode, r.data.len()));
            }
        })
        .unwrap();

    assert!(protocol.transport.script.is_empty(), "sobrou gravação");
    assert_eq!((image.width, image.height), (2480, 177));
    for row in 0..177 {
        for x in 0..2480 {
            assert_eq!(image.pixels[row * 2480 + x], pattern(x, row), "{x},{row}");
        }
    }
    // Sensor: 14 + 3 leituras de ajuste, 1 escura, 3 passadas de 4 blocos e 8
    // blocos de imagem. Memória: 4.
    let memory = readings.iter().filter(|r| r.0 == [0x1E, 0x83]).count();
    assert_eq!((readings.len() - memory, memory), (38, 4));
}

/// Troca as respostas iguais a `recorded` por `new`.
fn change_replies(script: &mut [Event], recorded: &str, new: &str) {
    let mut found = false;
    for event in script {
        if matches!(event, Event::Scanner(data) if *data == hex(recorded)) {
            *event = Event::Scanner(hex(new));
            found = true;
        }
    }
    assert!(found, "{recorded} não está na gravação");
}

#[test]
fn accepts_measures_that_differ_from_the_recording() {
    let mut script = recorded_scan();
    // Valores vistos no primeiro teste no scanner real, em 2026-12-23.
    change_replies(&mut script, "0100f4ffe8ff", "0100f8ffe7ff");
    change_replies(&mut script, "1c030000", "77777777");
    change_replies(&mut script, "e6000000", "e7000000");
    let mut different = Vec::new();
    protocol(script)
        .scan_gray_300(|r| {
            if r.recorded.is_some_and(|recorded| recorded != r.data) {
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
            "4550534f4e20202050657266656374696f6e2056333920202020312e3030",
        ),
        ("58000000", "28000000"),
    ] {
        let mut script = recorded_scan();
        change_replies(&mut script, recorded, new);
        let error = protocol(script).scan_gray_300(|_| {}).unwrap_err();
        assert!(matches!(error, Error::UnexpectedReply { .. }), "{error}");
    }
}

#[test]
fn stops_sending_after_an_unexpected_reply() {
    let recorded = recorded_scan();
    let replies: Vec<_> = (0..recorded.len())
        .filter(|&i| matches!(&recorded[i], Event::Scanner(data) if data == &[ACK]))
        .collect();
    for &index in replies.iter().step_by(23) {
        let mut script = recorded.clone();
        script[index] = Event::Scanner(vec![0x15]);
        let mut protocol = protocol(script);
        let error = protocol.scan_gray_300(|_| {}).unwrap_err();
        assert!(matches!(error, Error::UnexpectedReply { .. }), "{error}");
        // Nada foi trocado depois da resposta estranha.
        assert_eq!(protocol.transport.script.len(), recorded.len() - index - 1);
    }
}

#[test]
fn a_short_block_is_an_error() {
    let mut script = recorded_scan();
    for event in &mut script {
        if let Event::Scanner(data) = event
            && data.len() == 261_800
        {
            data.truncate(512);
            break;
        }
    }
    let error = protocol(script).scan_gray_300(|_| {}).unwrap_err();
    assert!(error.to_string().contains("261800 bytes"), "{error}");
}

fn fake_firmware() -> Firmware {
    Firmware {
        header: vec![1, 0, 1, 0],
        body: (0..65_536_u32).map(|i| (i % 253) as u8).collect(),
    }
}

/// Troca gravada na primeira digitalização, com o firmware trocado por um falso.
fn upload_script(firmware: &Firmware) -> Vec<Event> {
    let ok = || Event::Scanner(vec![ACK]);
    let sum = firmware.body.iter().map(|b| u32::from(*b)).sum::<u32>() % 256;
    vec![
        Event::Host(vec![0x1B, 0x06]),
        ok(),
        Event::Host(firmware.header.clone()),
        Event::Host(firmware.body.clone()),
        Event::Host(vec![u8::try_from(sum).unwrap()]),
        ok(),
        Event::Host(vec![0x1B, 0x16]),
        ok(),
        Event::Host(vec![0x80]),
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
