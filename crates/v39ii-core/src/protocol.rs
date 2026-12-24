use std::thread;
use std::time::{Duration, Instant};

use tracing::debug;

use crate::Error;
use crate::calibration::Calibration;
use crate::firmware::Firmware;
use crate::image::Assembler;
use crate::plan::{ScanPlan, TRAILER};
use crate::recipe::{self, Command, Part, Role, Slot, Step};
use crate::transport::Transport;

const ACK: u8 = 0x06;
const STATUS: [u8; 2] = [0x1B, 0x03];
/// Estado "pronto".
const READY: [u8; 2] = [0x18, 0x00];
/// Leva o carro ao topo da área.
const MOVE: [u8; 2] = [0x1E, 0x05];
/// Encerra a varredura. O "ok" só vem quando o carro chega à origem.
const FINISH: [u8; 2] = [0x1B, 0x40];

/// O que acontece durante uma varredura, na ordem.
pub enum Event<'a> {
    /// Leitura de calibração ou medida do scanner, para diagnóstico.
    Reading(Reading<'a>),
    /// A calibração terminou e a imagem vai começar.
    ImageStarted,
    /// Linhas prontas da imagem, no tamanho de [`ScanSettings::image_size`].
    ///
    /// [`ScanSettings::image_size`]: crate::ScanSettings::image_size
    Rows(&'a [u8]),
}

/// Dados que o scanner devolveu: leituras do sensor, da memória ou medidas.
pub struct Reading<'a> {
    /// Linha do comando no roteiro (`recipes/`).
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

/// Resposta do scanner parado a uma consulta conhecida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdleReply {
    /// Consulta, em hexadecimal.
    pub query: &'static str,
    /// Conteúdo cru.
    pub data: Vec<u8>,
}

/// Consultas sem parâmetros que o Epson Scan 2 faz antes de mover o carro.
/// Nenhuma muda ajustes nem liga o motor nas gravações.
const IDLE_QUERIES: [(&str, [u8; 2]); 3] = [
    ("1e 65", [0x1E, 0x65]),
    ("1e 9f", [0x1E, 0x9F]),
    ("1e 53", [0x1E, 0x53]),
];
/// Maior resposta aceita nessas consultas: um pacote USB.
const IDLE_REPLY_MAX: usize = 512;

/// Esperas. Os testes usam valores curtos.
pub struct Timing {
    /// Limite de cada transferência USB.
    pub transfer: Duration,
    /// Limite para o carro voltar à origem. De 216 mm, levou 8,7 s.
    pub finish: Duration,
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
            finish: Duration::from_secs(60),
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
            self.expect_ok("fim do firmware")?;
            self.command([0x1B, 0x16])?;
            self.write(&[0x80])?;
            self.expect_ok("partida do firmware")?;
            thread::sleep(self.timing.after_firmware);
        }
        self.wait_ready()?;
        Ok(upload)
    }

    /// Faz uma rodada de consultas com o scanner parado, para procurar os botões.
    ///
    /// Os bytes voltam sem conferência, porque é a mudança deles que interessa.
    /// Se o estado não for "pronto", a rodada para nele: não se sabe se o scanner
    /// aceita outro comando nessa hora.
    ///
    /// TODO(protocol-capture): nenhuma gravação mostra um botão apertado.
    pub fn idle_replies(&mut self) -> Result<Vec<IdleReply>, Error> {
        let status = self.query(STATUS)?;
        let ready = status == READY;
        let mut replies = vec![IdleReply {
            query: "1b 03",
            data: status,
        }];
        if ready {
            for (query, opcode) in IDLE_QUERIES {
                let data = self.query(opcode)?;
                replies.push(IdleReply { query, data });
            }
        }
        Ok(replies)
    }

    fn query(&mut self, opcode: [u8; 2]) -> Result<Vec<u8>, Error> {
        self.write(&opcode)?;
        self.transport.read(IDLE_REPLY_MAX, self.timing.transfer)
    }

    /// Repete o roteiro gravado, com a área de `plan` e a nossa calibração.
    pub fn scan(
        &mut self,
        plan: &ScanPlan,
        assembler: &mut Assembler,
        mut on_event: impl FnMut(Event<'_>),
    ) -> Result<(), Error> {
        let mut calibration = Calibration::new(plan.source.width, plan.planes());
        for step in recipe::parse(plan.source.recipe)? {
            let Step::Command(command) = step else {
                self.wait_ready()?;
                continue;
            };
            self.run(&command, plan, &mut calibration, assembler, &mut on_event)?;
            if command.opcode == MOVE {
                thread::sleep(self.timing.after_move);
            }
        }
        Ok(())
    }

    fn run(
        &mut self,
        command: &Command,
        plan: &ScanPlan,
        calibration: &mut Calibration,
        assembler: &mut Assembler,
        on_event: &mut impl FnMut(Event<'_>),
    ) -> Result<(), Error> {
        let [a, b] = command.opcode;
        let place = format!("{a:02x} {b:02x}, linha {} do roteiro", command.line);
        debug!("{place}");
        self.write(&command.opcode)?;

        let mut readings = Vec::new();
        for part in &command.parts {
            match part {
                Part::Send(data) => self.write(data)?,
                Part::Fill(slot) => {
                    let data = fill(*slot, plan, calibration)?;
                    self.write(&data)?;
                }
                Part::Expect(bytes) if command.opcode == FINISH => {
                    self.expect(&place, bytes, self.timing.finish)?;
                }
                Part::Expect(bytes) => self.expect(&place, bytes, self.timing.transfer)?,
                Part::Measure(recorded) => {
                    let data = self.read_exact(&place, recorded.len())?;
                    readings.push((data, Some(recorded.as_slice())));
                }
                Part::Data(role, len) => {
                    let data = self.read_exact(&place, *len)?;
                    match role {
                        Role::Dark => calibration.add_dark(&data),
                        Role::White => calibration.add_white(&data),
                        Role::Other => {}
                    }
                    readings.push((data, None));
                }
                Part::Image => self.read_image(&place, plan, assembler, on_event)?,
            }
        }
        // Só depois do comando, para não atrasar a leitura dos blocos seguintes.
        for (index, (data, recorded)) in readings.iter().enumerate() {
            on_event(Event::Reading(Reading {
                line: command.line,
                opcode: command.opcode,
                block: index + 1,
                data,
                recorded: *recorded,
            }));
        }
        Ok(())
    }

    fn read_image(
        &mut self,
        place: &str,
        plan: &ScanPlan,
        assembler: &mut Assembler,
        on_event: &mut impl FnMut(Event<'_>),
    ) -> Result<(), Error> {
        on_event(Event::ImageStarted);
        let mut rows = Vec::new();
        for len in plan.blocks() {
            let block = self.read_exact(place, len)?;
            for line in block[..len - TRAILER].chunks_exact(plan.bytes_per_line()) {
                assembler.push(line, &mut rows);
            }
            on_event(Event::Rows(&rows));
            rows.clear();
        }
        assembler.finish(&mut rows);
        on_event(Event::Rows(&rows));
        Ok(())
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
        self.expect_ok(&preview(&opcode))
    }

    fn write(&mut self, data: &[u8]) -> Result<(), Error> {
        self.transport.write(data, self.timing.transfer)
    }

    fn expect_ok(&mut self, place: &str) -> Result<(), Error> {
        self.expect(place, &[ACK], self.timing.transfer)
    }

    fn expect(&mut self, place: &str, expected: &[u8], limit: Duration) -> Result<(), Error> {
        let received = self.transport.read(expected.len(), limit)?;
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

fn fill(slot: Slot, plan: &ScanPlan, calibration: &mut Calibration) -> Result<Vec<u8>, Error> {
    if let Some(bytes) = plan.fill(slot, calibration.coarse()) {
        return Ok(bytes);
    }
    calibration
        .fill(slot)?
        .ok_or(Error::Calibration("valor sem conta no roteiro"))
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
