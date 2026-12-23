use std::io::{self, Read};
use std::sync::mpsc::{Receiver, channel};
use std::thread::{self, JoinHandle};

use tracing::warn;

use crate::Error;
use crate::firmware::Firmware;
use crate::image::Assembler;
use crate::plan::ScanPlan;
use crate::protocol::{Event, Protocol};
use crate::transport::Transport;

enum Message {
    ImageStarted,
    Rows(Vec<u8>),
}

/// Imagem que chega de outra thread. Funciona como uma `queue.Queue` do Python:
/// a thread do scanner põe, quem digitaliza tira.
pub struct ImageStream {
    receiver: Receiver<Result<Message, Error>>,
    current: Vec<u8>,
    /// Bytes de `current` já entregues.
    consumed: usize,
    /// Bytes que ainda faltam para completar a imagem.
    missing: usize,
}

/// Roda a varredura em outra thread, que vai até o fim mesmo que ninguém leia.
pub fn start<T: Transport + Send + 'static>(
    mut protocol: Protocol<T>,
    firmware: Firmware,
    plan: ScanPlan,
    mut assembler: Assembler,
    total: usize,
) -> (ImageStream, JoinHandle<()>) {
    // Sem limite de tamanho: se o programa parar de ler, a página em cor ocupa até
    // 27 MB em 300 dpi e 108 MB em 600. Um limite faria o scanner esperar no meio
    // da imagem, e a gravação não mostra como ele reage. Resolva antes de 1200 dpi.
    let (sender, receiver) = channel();
    let worker = thread::spawn(move || {
        let result = protocol.start(&firmware).and_then(|_| {
            protocol.scan(&plan, &mut assembler, |event| {
                let message = match event {
                    Event::Reading(_) => return,
                    Event::ImageStarted => Message::ImageStarted,
                    Event::Rows(rows) => Message::Rows(rows.to_vec()),
                };
                // Falha quando a leitura foi descartada: é o cancelamento.
                let _ = sender.send(Ok(message));
            })
        });
        if let Err(error) = result {
            warn!(hint = error.hint(), "{error}");
            let _ = sender.send(Err(error));
        }
    });
    let stream = ImageStream {
        receiver,
        current: Vec::new(),
        consumed: 0,
        missing: total,
    };
    (stream, worker)
}

impl ImageStream {
    /// Espera a calibração terminar.
    pub fn wait_image(self) -> Result<Self, Error> {
        match self.receiver.recv() {
            Ok(Ok(_)) => Ok(self),
            Ok(Err(error)) => Err(error),
            Err(_) => Err(Error::Interrupted),
        }
    }
}

impl Read for ImageStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() || self.missing == 0 {
            return Ok(0);
        }
        while self.consumed == self.current.len() {
            match self.receiver.recv() {
                Ok(Ok(Message::Rows(rows))) => {
                    self.current = rows;
                    self.consumed = 0;
                }
                Ok(Ok(Message::ImageStarted)) => {}
                Ok(Err(error)) => return Err(io::Error::other(error)),
                Err(_) => return Err(io::Error::other(Error::Interrupted)),
            }
        }
        let count = buffer.len().min(self.current.len() - self.consumed);
        buffer[..count].copy_from_slice(&self.current[self.consumed..][..count]);
        self.consumed += count;
        self.missing = self.missing.saturating_sub(count);
        Ok(count)
    }
}
