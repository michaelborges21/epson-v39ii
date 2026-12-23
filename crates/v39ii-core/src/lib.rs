//! Núcleo do driver user-space para o Epson Perfection V39 II (GT-S660).
//!
//! Por enquanto cobre a descoberta do aparelho, a leitura dos descritores, a
//! reserva da interface USB e uma varredura simulada. Nenhum byte é enviado aos endpoints bulk: o
//! protocolo do cabo ainda depende de captura, `TODO(protocol-capture)`.

mod device;
mod error;
mod layout;
mod params;
mod simulated;

pub use device::{Scanner, ScannerInfo, find_scanners};
pub use error::Error;
pub use layout::{DeviceSummary, Direction, Endpoint, Interface, Layout, TransferType};
pub use params::{
    Area, ColorMode, ImageSize, MAX_HEIGHT_MM, MAX_WIDTH_MM, RESOLUTIONS, ScanSettings,
};
pub use simulated::SimulatedScan;

/// Vendor ID da Seiko Epson.
pub const VENDOR_ID: u16 = 0x04b8;
/// Product ID do Perfection V39 II. O V39 anterior é `0x013d`.
pub const PRODUCT_ID: u16 = 0x013f;
/// Única interface do aparelho.
pub const INTERFACE: u8 = 0;
