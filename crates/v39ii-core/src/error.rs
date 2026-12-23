use std::path::PathBuf;

use nusb::ErrorKind;

/// Falhas ao localizar, abrir ou reservar o scanner.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// Nenhum aparelho com o ID do V39 II no barramento.
    #[error("nenhum Epson V39 II (04b8:013f) encontrado")]
    NotFound,

    /// O usuário atual não pode abrir o nó do dispositivo.
    #[error("sem permissão para abrir {}", node.display())]
    PermissionDenied {
        /// Nó em `/dev/bus/usb`.
        node: PathBuf,
    },

    /// Outro processo ou driver do kernel está com a interface.
    #[error("o scanner está em uso por outro programa")]
    Busy,

    /// O cabo foi retirado ou o aparelho reiniciou.
    #[error("o scanner foi desconectado")]
    Disconnected,

    /// Os descritores não têm o formato esperado do V39 II.
    #[error("descritores USB inesperados: {0}")]
    UnexpectedLayout(&'static str),

    /// O comando de varredura ainda não foi descoberto.
    #[error("este driver ainda não sabe digitalizar com o V39 II")]
    ProtocolUnknown,

    /// Outra falha do sistema ou do nusb.
    #[error("falha USB ao {action}")]
    Usb {
        /// O que estava sendo feito.
        action: &'static str,
        /// Causa original.
        #[source]
        source: nusb::Error,
    },
}

impl Error {
    /// O que a pessoa pode fazer para resolver, quando há algo a sugerir.
    #[must_use]
    pub fn hint(&self) -> Option<&'static str> {
        match self {
            Self::NotFound => Some("confira o cabo e procure por 04b8:013f na saída do lsusb"),
            Self::PermissionDenied { .. } => Some(
                "instale a regra com packaging/install-udev.sh e reconecte o cabo; \
                 por SSH, o usuário precisa estar no grupo scanner",
            ),
            Self::Busy => {
                Some("feche o Epson Scan 2, o simple-scan ou outro programa de digitalização")
            }
            Self::Disconnected => Some("reconecte o cabo e tente de novo"),
            Self::UnexpectedLayout(_) => {
                Some("rode `lsusb -v -d 04b8:013f` e compare com o README")
            }
            Self::ProtocolUnknown => {
                Some("para testar o caminho até o programa, use V39II_SIMULATE=1")
            }
            Self::Usb { .. } => None,
        }
    }

    pub(crate) fn from_usb(source: nusb::Error, action: &'static str, node: PathBuf) -> Self {
        match source.kind() {
            ErrorKind::PermissionDenied => Self::PermissionDenied { node },
            ErrorKind::Busy => Self::Busy,
            ErrorKind::Disconnected => Self::Disconnected,
            _ => Self::Usb { action, source },
        }
    }
}
