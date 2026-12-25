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

    /// Resolução sem gravação que ensine os comandos.
    #[error("{dpi} dpi ainda não é suportado")]
    UnsupportedResolution {
        /// Valor pedido.
        dpi: u16,
    },

    /// As leituras do sensor não permitem corrigir a luz.
    #[error("calibração impossível: {0}")]
    Calibration(&'static str),

    /// O firmware da Epson não está nos lugares conhecidos.
    #[error("firmware esfw0282.bin não encontrado")]
    FirmwareNotFound,

    /// O arquivo de firmware não pôde ser lido.
    #[error("não foi possível ler {}", path.display())]
    FirmwareUnreadable {
        /// Arquivo pedido.
        path: PathBuf,
        /// Causa original.
        #[source]
        source: std::io::Error,
    },

    /// O arquivo não é o firmware conhecido. Nada foi enviado.
    #[error("{} não é o firmware esperado (SHA-256 diferente)", path.display())]
    FirmwareMismatch {
        /// Arquivo recusado.
        path: PathBuf,
    },

    /// Não há pacote da Epson em `~/Downloads` nem Epson Scan 2 instalado.
    #[error("pacote do Epson Scan 2 não encontrado em ~/Downloads")]
    PackageNotFound,

    /// O pacote não pôde ser aberto.
    #[error("não foi possível abrir {}", path.display())]
    PackageUnreadable {
        /// Pacote pedido.
        path: PathBuf,
        /// Causa original.
        #[source]
        source: std::io::Error,
    },

    /// O pacote abriu, mas não traz o firmware.
    #[error("{} não contém o esfw0282.bin", path.display())]
    FirmwareNotInPackage {
        /// Pacote examinado.
        path: PathBuf,
    },

    /// A cópia do firmware não pôde ser gravada.
    #[error("não foi possível gravar {}", path.display())]
    FirmwareNotSaved {
        /// Destino da cópia.
        path: PathBuf,
        /// Causa original.
        #[source]
        source: std::io::Error,
    },

    /// O roteiro embutido no driver tem uma linha que ele não entende.
    #[error("linha {line} do roteiro inválida")]
    Recipe {
        /// Linha do arquivo.
        line: usize,
    },

    /// O scanner respondeu algo que não está na gravação.
    #[error("resposta inesperada em {place}: esperado {expected}, recebido {received}")]
    UnexpectedReply {
        /// Comando em que aconteceu.
        place: String,
        /// O que a gravação mostra.
        expected: String,
        /// O que chegou.
        received: String,
    },

    /// A thread da varredura acabou antes da imagem.
    #[error("a varredura parou antes do fim")]
    Interrupted,

    /// O programa parou de receber a imagem e ela encheu a memória reservada.
    #[error("o programa demorou demais para receber a imagem")]
    SlowReader,

    /// O scanner não respondeu no limite.
    #[error("tempo esgotado ao {action}")]
    Timeout {
        /// O que estava sendo feito.
        action: &'static str,
    },

    /// O scanner aceitou só parte dos bytes.
    #[error("o scanner aceitou só {sent} de {wanted} bytes")]
    ShortWrite {
        /// Bytes aceitos.
        sent: usize,
        /// Bytes enviados.
        wanted: usize,
    },

    /// Uma transferência USB falhou.
    #[error("falha USB ao {action}")]
    Transfer {
        /// Enviar ou receber.
        action: &'static str,
        /// Causa original.
        #[source]
        source: nusb::transfer::TransferError,
    },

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
                "reconecte o cabo; se continuar, instale o pacote epson-v39ii ou rode packaging/install-udev.sh; \
                 por SSH, o usuário precisa estar no grupo scanner",
            ),
            Self::Busy => {
                Some("feche o Epson Scan 2, o simple-scan ou outro programa de digitalização")
            }
            Self::Disconnected => Some("reconecte o cabo e tente de novo"),
            Self::UnexpectedLayout(_) => {
                Some("rode `lsusb -v -d 04b8:013f` e compare com o README")
            }
            Self::UnsupportedResolution { .. } => Some("use 75, 150, 300, 600, 1200 ou 2400 dpi"),
            Self::SlowReader => Some(
                "digitalize uma área menor ou use uma resolução mais baixa; \
                 o scanner termina a página antes de aceitar outra",
            ),
            Self::FirmwareNotFound => Some(
                "baixe o Epson Scan 2 para Linux no site da Epson e rode `v39ii-cli install-firmware`; não precisa instalá-lo",
            ),
            Self::PackageNotFound | Self::FirmwareNotInPackage { .. } => Some(
                "baixe o Epson Scan 2 para Linux (deb 64bit) no site da Epson; se ele estiver em \
                 outra pasta, rode `v39ii-cli install-firmware caminho-do-arquivo`",
            ),
            Self::PackageUnreadable { .. } => Some(
                "a causa está na mensagem acima; se o arquivo estiver incompleto, baixe de novo",
            ),
            Self::FirmwareMismatch { .. } => {
                Some("use o esfw0282.bin do Epson Scan 2 6.7.80.0, sem alterações")
            }
            Self::UnexpectedReply { .. }
            | Self::Timeout { .. }
            | Self::ShortWrite { .. }
            | Self::Calibration(_)
            | Self::Interrupted
            | Self::Transfer { .. } => Some(
                "o driver parou de enviar comandos. Tire o cabo USB, espere 10 segundos e \
                 reconecte antes de tentar de novo",
            ),
            Self::FirmwareUnreadable { .. }
            | Self::FirmwareNotSaved { .. }
            | Self::Recipe { .. }
            | Self::Usb { .. } => None,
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
