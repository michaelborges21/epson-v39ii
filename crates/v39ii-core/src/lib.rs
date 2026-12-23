//! Núcleo do driver user-space para o Epson Perfection V39 II (GT-S660).
//!
//! Cobre a descoberta do aparelho, os descritores, o envio do firmware, a
//! varredura a 300 dpi em cor e em cinza e uma varredura simulada. Os comandos vêm de uma gravação do
//! Epson Scan 2; o que ela não mostra está marcado com `TODO(protocol-capture)`.

mod calibration;
mod device;
mod error;
mod firmware;
mod image;
mod layout;
mod params;
mod plan;
mod protocol;
mod recipe;
mod simulated;
mod stream;
mod transport;

pub use device::{Scanner, ScannerInfo, find_scanners};
pub use error::Error;
pub use firmware::Firmware;
pub use layout::{DeviceSummary, Direction, Endpoint, Interface, Layout, TransferType};
pub use params::{
    Area, ColorMode, ImageSize, MAX_HEIGHT_MM, MAX_WIDTH_MM, RESOLUTIONS, ScanSettings,
};
pub use protocol::{Event, Reading};
pub use simulated::SimulatedScan;

/// Vendor ID da Seiko Epson.
pub const VENDOR_ID: u16 = 0x04b8;
/// Product ID do Perfection V39 II. O V39 anterior é `0x013d`.
pub const PRODUCT_ID: u16 = 0x013f;
/// Única interface do aparelho.
pub const INTERFACE: u8 = 0;
