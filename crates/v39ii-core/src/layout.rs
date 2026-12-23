use nusb::descriptors::ConfigurationDescriptor;
pub use nusb::descriptors::TransferType;
pub use nusb::transfer::Direction;

use crate::{Error, INTERFACE};

/// Campos do descritor de dispositivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceSummary {
    /// Versão USB em BCD (`0x0200` = 2.00).
    pub usb_version: u16,
    /// Versão do aparelho em BCD.
    pub device_version: u16,
    /// Classe, subclasse e protocolo.
    pub class: (u8, u8, u8),
    /// Tamanho máximo de pacote do endpoint 0.
    pub max_packet_size_0: u8,
}

/// Configuração ativa com suas interfaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// `bConfigurationValue`.
    pub configuration: u8,
    /// Corrente máxima em mA. Vale para USB 2.0, em unidades de 2 mA.
    pub max_power_ma: u16,
    /// Interfaces, uma entrada por alternate setting.
    pub interfaces: Vec<Interface>,
}

/// Uma interface em um alternate setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interface {
    /// `bInterfaceNumber`.
    pub number: u8,
    /// `bAlternateSetting`.
    pub alternate: u8,
    /// Classe, subclasse e protocolo.
    pub class: (u8, u8, u8),
    /// Endpoints declarados.
    pub endpoints: Vec<Endpoint>,
}

/// Um endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Endpoint {
    /// Endereço, com o bit 7 indicando IN.
    pub address: u8,
    /// Sentido, visto do computador.
    pub direction: Direction,
    /// Bulk, interrupção, isócrono ou controle.
    pub transfer_type: TransferType,
    /// Tamanho máximo de pacote em bytes.
    pub max_packet_size: usize,
}

impl Layout {
    pub(crate) fn from_descriptor(config: &ConfigurationDescriptor<'_>) -> Self {
        Self {
            configuration: config.configuration_value(),
            max_power_ma: u16::from(config.max_power()) * 2,
            interfaces: config
                .interface_alt_settings()
                .map(|i| Interface {
                    number: i.interface_number(),
                    alternate: i.alternate_setting(),
                    class: (i.class(), i.subclass(), i.protocol()),
                    endpoints: i
                        .endpoints()
                        .map(|e| Endpoint {
                            address: e.address(),
                            direction: e.direction(),
                            transfer_type: e.transfer_type(),
                            max_packet_size: e.max_packet_size(),
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    /// Par de endpoints bulk (IN, OUT) usado para falar com o scanner.
    ///
    /// # Errors
    ///
    /// [`Error::UnexpectedLayout`] se faltar a interface 0 ou um dos endpoints.
    pub fn bulk_pair(&self) -> Result<(Endpoint, Endpoint), Error> {
        let interface = self
            .interfaces
            .iter()
            .find(|i| i.number == INTERFACE && i.alternate == 0)
            .ok_or(Error::UnexpectedLayout("interface 0 ausente"))?;
        let bulk = |direction| {
            interface
                .endpoints
                .iter()
                .find(|e| e.transfer_type == TransferType::Bulk && e.direction == direction)
                .copied()
        };
        Ok((
            bulk(Direction::In).ok_or(Error::UnexpectedLayout("endpoint bulk IN ausente"))?,
            bulk(Direction::Out).ok_or(Error::UnexpectedLayout("endpoint bulk OUT ausente"))?,
        ))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Configuração do V39 II remontada a partir do `lsusb -v` de um aparelho real.
    const V39II: [u8; 32] = [
        0x09, 0x02, 0x20, 0x00, 0x01, 0x01, 0x00, 0x80, 0xfa, // configuração
        0x09, 0x04, 0x00, 0x00, 0x02, 0xff, 0xff, 0xff, 0x00, // interface 0
        0x07, 0x05, 0x81, 0x02, 0x00, 0x02, 0xff, // EP 1 IN
        0x07, 0x05, 0x02, 0x02, 0x00, 0x02, 0xff, // EP 2 OUT
    ];

    fn parse(bytes: &[u8]) -> Layout {
        Layout::from_descriptor(&ConfigurationDescriptor::new(bytes).unwrap())
    }

    #[test]
    fn reads_the_real_descriptors() {
        let layout = parse(&V39II);
        assert_eq!((layout.configuration, layout.max_power_ma), (1, 500));
        assert_eq!(layout.interfaces.len(), 1);
        assert_eq!(layout.interfaces[0].class, (0xff, 0xff, 0xff));

        let (input, output) = layout.bulk_pair().unwrap();
        assert_eq!((input.address, input.max_packet_size), (0x81, 512));
        assert_eq!((output.address, output.max_packet_size), (0x02, 512));
    }

    #[test]
    fn has_no_interrupt_endpoint_for_the_buttons() {
        let layout = parse(&V39II);
        assert!(
            layout.interfaces[0]
                .endpoints
                .iter()
                .all(|e| e.transfer_type == TransferType::Bulk)
        );
    }

    #[test]
    fn rejects_a_device_without_bulk_out() {
        let mut bytes = V39II;
        bytes[28] = 0x03; // EP 2 OUT vira interrupção
        assert!(matches!(
            parse(&bytes).bulk_pair(),
            Err(Error::UnexpectedLayout("endpoint bulk OUT ausente"))
        ));
    }

    #[test]
    fn rejects_a_device_without_interface_zero() {
        let mut bytes = V39II;
        bytes[11] = 1;
        assert!(matches!(
            parse(&bytes).bulk_pair(),
            Err(Error::UnexpectedLayout("interface 0 ausente"))
        ));
    }
}
