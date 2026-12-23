use std::time::Duration;

use nusb::transfer::{Buffer, Bulk, In, Out, TransferError};
use nusb::{Endpoint, Interface};

use crate::{Error, Layout};

/// Troca de bytes com o scanner. Um trait é como um `Protocol` do Python: os
/// testes usam um scanner emulado no lugar do USB.
pub trait Transport {
    /// Envia `data` em uma única transferência.
    fn write(&mut self, data: &[u8], timeout: Duration) -> Result<(), Error>;
    /// Recebe uma transferência de no máximo `max` bytes. Pode vir menor.
    fn read(&mut self, max: usize, timeout: Duration) -> Result<Vec<u8>, Error>;
}

/// Os dois endpoints bulk do scanner real.
pub struct UsbTransport {
    input: Endpoint<Bulk, In>,
    output: Endpoint<Bulk, Out>,
    /// Formas do número de série a apagar de tudo o que chega.
    secrets: Vec<Vec<u8>>,
}

impl UsbTransport {
    pub fn new(
        interface: &Interface,
        layout: &Layout,
        serial: Option<&str>,
    ) -> Result<Self, Error> {
        let (input, output) = layout.bulk_pair()?;
        let fail = |source| Error::Usb {
            action: "abrir os endpoints",
            source,
        };
        Ok(Self {
            input: interface.endpoint(input.address).map_err(fail)?,
            output: interface.endpoint(output.address).map_err(fail)?,
            secrets: serial.map(serial_patterns).unwrap_or_default(),
        })
    }
}

impl Transport for UsbTransport {
    fn write(&mut self, data: &[u8], timeout: Duration) -> Result<(), Error> {
        let done = self.output.transfer_blocking(data.to_vec().into(), timeout);
        done.status.map_err(|e| transfer_error(e, "enviar"))?;
        if done.actual_len == data.len() {
            Ok(())
        } else {
            Err(Error::ShortWrite {
                sent: done.actual_len,
                wanted: data.len(),
            })
        }
    }

    fn read(&mut self, max: usize, timeout: Duration) -> Result<Vec<u8>, Error> {
        // O USB exige pedir múltiplos do pacote (512). Um pacote menor encerra
        // a transferência, então pedir a mais não faz esperar.
        let request = max.max(1).next_multiple_of(self.input.max_packet_size());
        let mut data = self
            .input
            .transfer_blocking(Buffer::new(request), timeout)
            .into_result()
            .map_err(|e| transfer_error(e, "receber"))?
            .into_vec();
        for secret in &self.secrets {
            redact(&mut data, secret);
        }
        Ok(data)
    }
}

fn transfer_error(source: TransferError, action: &'static str) -> Error {
    match source {
        TransferError::Cancelled => Error::Timeout { action },
        TransferError::Disconnected => Error::Disconnected,
        source => Error::Transfer { action, source },
    }
}

/// O número de série em ASCII e em UTF-16, como pode aparecer na memória.
fn serial_patterns(serial: &str) -> Vec<Vec<u8>> {
    let serial = serial.trim();
    if serial.len() < 4 {
        return Vec::new();
    }
    vec![
        serial.as_bytes().to_vec(),
        serial.encode_utf16().flat_map(u16::to_le_bytes).collect(),
    ]
}

fn redact(data: &mut [u8], secret: &[u8]) {
    let mut start = 0;
    while let Some(found) = data[start..]
        .windows(secret.len())
        .position(|window| window == secret)
    {
        start += found;
        data[start..start + secret.len()].fill(b'X');
        start += secret.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn erases_the_serial_number_in_both_encodings() {
        let mut data = b"..ABC123..A\0B\0C\x001\x002\x003\0..ABC123".to_vec();
        for secret in serial_patterns("ABC123") {
            redact(&mut data, &secret);
        }
        assert_eq!(data, b"..XXXXXX..XXXXXXXXXXXX..XXXXXX");
    }
}
