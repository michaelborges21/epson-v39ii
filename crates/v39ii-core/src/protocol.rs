use std::thread;
use std::time::{Duration, Instant};

use tracing::debug;

use crate::Error;
use crate::firmware::Firmware;
use crate::image::{GrayImage, decode_gray_300};
use crate::recipe::{self, Command, Part, Step};
use crate::transport::Transport;

const ACK: u8 = 0x06;
const STATUS: [u8; 2] = [0x1B, 0x03];
/// Leva o carro ao topo da área.
const MOVE: [u8; 2] = [0x1E, 0x05];
/// Lê os blocos do sensor.
const READ_SENSOR: [u8; 2] = [0x1E, 0x47];

/// Dados que o scanner devolveu: leituras do sensor, da memória ou medidas.
pub struct Reading<'a> {
    /// Linha do comando em `recipes/cinza300.txt`.
    pub line: usize,
    /// Código do comando.
    pub opcode: [u8; 2],
    /// Posição do bloco na resposta, a partir de 1.
    pub block: usize,
    /// Conteúdo cru.
    pub data: &'a [u8],
    /// Nas medidas curtas, o que o scanner da gravação respondeu.
    pub recorded: Option<&'a [u8]>,
}

/// Esperas. Os testes usam valores curtos.
pub struct Timing {
    /// Limite de cada transferência USB.
    pub transfer: Duration,
    /// Limite para o scanner ficar pronto.
    pub ready: Duration,
    /// Intervalo entre consultas de estado.
    pub poll: Duration,
    /// Pausa depois de ligar o firmware.
    pub after_firmware: Duration,
    /// Pausa depois de mandar o carro se mover.
    pub after_move: Duration,
}

impl Default for Timing {
    /// Na gravação: consultas a cada 100 ms, pausas de 1 s e 400 ms, e pronto
    /// cerca de 9 s depois do firmware.
    fn default() -> Self {
        Self {
            transfer: Duration::from_secs(20),
            ready: Duration::from_secs(30),
            poll: Duration::from_millis(100),
            after_firmware: Duration::from_secs(1),
            after_move: Duration::from_millis(400),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    NoFirmware,
    Busy,
    Ready,
}

/// Conversa com o scanner. O primeiro erro encerra a operação: nada mais é
/// enviado, porque nenhum comando de cancelamento foi gravado.
pub struct Protocol<T> {
    pub transport: T,
    pub timing: Timing,
}

impl<T: Transport> Protocol<T> {
    /// Deixa o scanner pronto. Devolve `true` se precisou enviar o firmware.
    pub fn start(&mut self, firmware: &Firmware) -> Result<bool, Error> {
        let upload = self.state()? == State::NoFirmware;
        if upload {
            debug!("enviando o firmware");
            self.command([0x1B, 0x06])?;
            self.write(&firmware.header)?;
            self.write(&firmware.body)?;
            self.write(&[firmware.checksum()])?;
            self.expect("fim do firmware", &[ACK])?;
            self.command([0x1B, 0x16])?;
            self.write(&[0x80])?;
            self.expect("partida do firmware", &[ACK])?;
            thread::sleep(self.timing.after_firmware);
        }
        self.wait_ready()?;
        Ok(upload)
    }

    /// Repete o roteiro gravado de 300 dpi em cinza.
    ///
    /// `on_reading` recebe cada leitura assim que o comando dela termina.
    pub fn scan_gray_300(
        &mut self,
        mut on_reading: impl FnMut(&Reading<'_>),
    ) -> Result<GrayImage, Error> {
        let mut last_sensor = Vec::new();
        for step in recipe::gray_300()? {
            let Step::Command(command) = step else {
                self.wait_ready()?;
                continue;
            };
            let blocks = self.run(&command)?;
            let recorded = command.parts.iter().find_map(|part| match part {
                Part::Measure(bytes) => Some(bytes.as_slice()),
                _ => None,
            });
            for (index, data) in blocks.iter().enumerate() {
                on_reading(&Reading {
                    line: command.line,
                    opcode: command.opcode,
                    block: index + 1,
                    data,
                    recorded,
                });
            }
            if command.opcode == READ_SENSOR {
                last_sensor = blocks; // a última leitura do roteiro é a imagem
            }
            if command.opcode == MOVE {
                thread::sleep(self.timing.after_move);
            }
        }
        Ok(decode_gray_300(&last_sensor))
    }

    fn run(&mut self, command: &Command) -> Result<Vec<Vec<u8>>, Error> {
        let [a, b] = command.opcode;
        let place = format!("{a:02x} {b:02x}, linha {} do roteiro", command.line);
        debug!("{place}");
        self.write(&command.opcode)?;
        let mut blocks = Vec::new();
        for part in &command.parts {
            match part {
                Part::Send(data) => self.write(data)?,
                Part::Expect(bytes) => self.expect(&place, bytes)?,
                Part::Measure(recorded) => {
                    blocks.push(self.read_exact(&place, recorded.len())?);
                }
                Part::Data(len) => blocks.push(self.read_exact(&place, *len)?),
            }
        }
        Ok(blocks)
    }

    fn state(&mut self) -> Result<State, Error> {
        self.write(&STATUS)?;
        let reply = self.read_exact("estado", 2)?;
        match reply[..] {
            [0x08, 0x00] => Ok(State::NoFirmware),
            [0x18, 0x00] => Ok(State::Ready),
            [0x1A | 0x58 | 0x5A, 0x00] => Ok(State::Busy),
            _ => Err(Error::UnexpectedReply {
                place: "estado".into(),
                expected: "08 00, 18 00, 1a 00, 58 00 ou 5a 00".into(),
                received: preview(&reply),
            }),
        }
    }

    fn wait_ready(&mut self) -> Result<(), Error> {
        let start = Instant::now();
        loop {
            match self.state()? {
                State::Ready => return Ok(()),
                State::NoFirmware => {
                    return Err(Error::UnexpectedReply {
                        place: "estado".into(),
                        expected: "18 00".into(),
                        received: "08 00 (sem firmware)".into(),
                    });
                }
                State::Busy if start.elapsed() > self.timing.ready => {
                    return Err(Error::Timeout {
                        action: "esperar o scanner ficar pronto",
                    });
                }
                State::Busy => thread::sleep(self.timing.poll),
            }
        }
    }

    /// Envia um código e espera o "ok" do scanner.
    fn command(&mut self, opcode: [u8; 2]) -> Result<(), Error> {
        self.write(&opcode)?;
        self.expect(&preview(&opcode), &[ACK])
    }

    fn write(&mut self, data: &[u8]) -> Result<(), Error> {
        self.transport.write(data, self.timing.transfer)
    }

    fn expect(&mut self, place: &str, expected: &[u8]) -> Result<(), Error> {
        let received = self.transport.read(expected.len(), self.timing.transfer)?;
        if received == expected {
            return Ok(());
        }
        Err(Error::UnexpectedReply {
            place: place.to_owned(),
            expected: preview(expected),
            received: preview(&received),
        })
    }

    fn read_exact(&mut self, place: &str, len: usize) -> Result<Vec<u8>, Error> {
        let data = self.transport.read(len, self.timing.transfer)?;
        if data.len() == len {
            return Ok(data);
        }
        Err(Error::UnexpectedReply {
            place: place.to_owned(),
            expected: format!("{len} bytes"),
            received: format!("{} bytes: {}", data.len(), preview(&data)),
        })
    }
}

/// Até 48 bytes em hexadecimal, para mensagens de erro.
fn preview(data: &[u8]) -> String {
    let mut text = data
        .iter()
        .take(48)
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join(" ");
    if data.len() > 48 {
        text.push_str(" ...");
    }
    text
}

#[cfg(test)]
#[path = "protocol_tests.rs"]
mod tests;
