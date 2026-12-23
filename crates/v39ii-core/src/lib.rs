//! Núcleo do driver user-space para o Epson Perfection V39 II (GT-S660).
//!
//! Por enquanto cobre a descoberta do aparelho, a leitura dos descritores e a
//! reserva da interface USB. Nenhum byte é enviado aos endpoints bulk: o
//! protocolo do cabo ainda depende de captura, `TODO(protocol-capture)`.

mod device;
mod error;
mod layout;

pub use device::{Scanner, ScannerInfo, find_scanners};
pub use error::Error;
pub use layout::{DeviceSummary, Direction, Endpoint, Interface, Layout, TransferType};

/// Vendor ID da Seiko Epson.
pub const VENDOR_ID: u16 = 0x04b8;
/// Product ID do Perfection V39 II. O V39 anterior é `0x013d`.
pub const PRODUCT_ID: u16 = 0x013f;
/// Única interface do aparelho.
pub const INTERFACE: u8 = 0;
