//! Backend SANE para o Epson Perfection V39 II (GT-S660).
//!
//! O SANE é a camada que os programas de digitalização do Linux usam. Ele
//! carrega esta biblioteca (`libsane-v39ii.so.1`) e chama as funções
//! `sane_v39ii_*` do módulo `ffi`. O trabalho de verdade fica em `v39ii-core`.
//!
//! O scanner já aparece nos programas, mas ainda não digitaliza: `sane_start`
//! devolve `SANE_STATUS_UNSUPPORTED`. Com `V39II_SIMULATE=1` no ambiente surge
//! também um scanner simulado, que entrega uma imagem de teste.

mod devices;
mod ffi;
mod handle;
mod options;
#[allow(
    dead_code,
    missing_docs,
    non_camel_case_types,
    non_snake_case,
    clippy::all
)]
mod sys;

use tracing::warn;
use v39ii_core::Error;

/// Traduz um erro do núcleo para o código que o SANE entende.
///
/// O SANE só transmite um número, então a mensagem completa vai para o log.
fn status_from(error: &Error) -> sys::SANE_Status {
    warn!(hint = error.hint(), "{error}");
    match error {
        Error::NotFound => sys::SANE_STATUS_INVAL,
        Error::PermissionDenied { .. } => sys::SANE_STATUS_ACCESS_DENIED,
        Error::Busy => sys::SANE_STATUS_DEVICE_BUSY,
        Error::ProtocolUnknown => sys::SANE_STATUS_UNSUPPORTED,
        _ => sys::SANE_STATUS_IO_ERROR,
    }
}
