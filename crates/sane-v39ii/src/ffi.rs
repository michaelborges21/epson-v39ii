//! Funções C que o SANE procura na biblioteca.
//!
//! O carregador do SANE procura `sane_<backend>_<função>`, por isso os nomes
//! têm `v39ii`. Todas validam os ponteiros nulos e passam por [`guard`], porque
//! um `panic` do Rust não pode atravessar para o código C.
//!
//! O contrato vem do padrão SANE: ponteiros não nulos são válidos, e um handle
//! não é usado depois de `sane_close`.
#![allow(clippy::missing_safety_doc)]

use std::env;
use std::ffi::{CStr, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::slice;
use std::sync::Mutex;

use tracing::error;
use tracing_subscriber::EnvFilter;

use crate::devices::{Device, DeviceList};
use crate::handle::Handle;
use crate::options::{self, Value};
use crate::status_from;
use crate::sys::*;

/// Última lista entregue. O SANE a lê até a próxima busca ou `sane_exit`.
static DEVICES: Mutex<Option<DeviceList>> = Mutex::new(None);

/// Executa `body` e transforma erro ou `panic` em código do SANE.
fn guard(body: impl FnOnce() -> Result<(), SANE_Status>) -> SANE_Status {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(Ok(())) => SANE_STATUS_GOOD,
        Ok(Err(status)) => status,
        Err(_) => {
            error!("falha interna no backend");
            SANE_STATUS_IO_ERROR
        }
    }
}

/// # Safety
///
/// `handle` é nulo ou veio de `sane_open` e ainda não foi fechado.
unsafe fn handle_ref<'a>(handle: SANE_Handle) -> Result<&'a Handle, SANE_Status> {
    // SAFETY: garantido por quem chama.
    unsafe { handle.cast::<Handle>().as_ref() }.ok_or(SANE_STATUS_INVAL)
}

/// Liga o log em stderr se `SANE_DEBUG_V39II` tiver um nível de 1 a 4.
fn init_logging() {
    let level = match env::var("SANE_DEBUG_V39II")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        None | Some(0) => return,
        Some(1) => "warn",
        Some(2) => "info",
        Some(3) => "debug",
        Some(4_u32..) => "trace",
    };
    // Só as nossas crates: o log do nusb poderia mostrar o número de série.
    let filter = EnvFilter::new(format!("off,v39ii_core={level},sane_v39ii={level}"));
    // Falha se já houver um log ativo, o que acontece no segundo sane_init.
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .try_init();
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sane_v39ii_init(
    version_code: *mut SANE_Int,
    _authorize: SANE_Auth_Callback,
) -> SANE_Status {
    guard(|| {
        init_logging();
        // SAFETY: o SANE passa um ponteiro nulo ou válido para escrita.
        if let Some(version) = unsafe { version_code.as_mut() } {
            *version = (SANE_CURRENT_MAJOR << 24) | (SANE_CURRENT_MINOR << 16);
        }
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn sane_v39ii_exit() {
    guard(|| {
        *DEVICES.lock().map_err(|_| SANE_STATUS_IO_ERROR)? = None;
        Ok(())
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sane_v39ii_get_devices(
    device_list: *mut *const *const SANE_Device,
    _local_only: SANE_Bool,
) -> SANE_Status {
    guard(|| {
        // SAFETY: o SANE passa um ponteiro nulo ou válido para escrita.
        let output = unsafe { device_list.as_mut() }.ok_or(SANE_STATUS_INVAL)?;
        let mut current = DEVICES.lock().map_err(|_| SANE_STATUS_IO_ERROR)?;
        *output = current.insert(DeviceList::detect()).as_ptr();
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sane_v39ii_open(
    device_name: SANE_String_Const,
    handle: *mut SANE_Handle,
) -> SANE_Status {
    guard(|| {
        if device_name.is_null() {
            return Err(SANE_STATUS_INVAL);
        }
        // SAFETY: o SANE passa um ponteiro nulo ou válido para escrita.
        let output = unsafe { handle.as_mut() }.ok_or(SANE_STATUS_INVAL)?;
        // SAFETY: não é nulo, e o SANE garante o nulo no fim do texto.
        let name = unsafe { CStr::from_ptr(device_name) };
        let device = Device::open(name).map_err(|error| status_from(&error))?;
        *output = Box::into_raw(Box::new(Handle::new(device))).cast();
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sane_v39ii_close(handle: SANE_Handle) {
    guard(|| {
        if !handle.is_null() {
            // SAFETY: veio do Box::into_raw em sane_open e é fechado uma vez só.
            drop(unsafe { Box::from_raw(handle.cast::<Handle>()) });
        }
        Ok(())
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sane_v39ii_get_option_descriptor(
    handle: SANE_Handle,
    option: SANE_Int,
) -> *const SANE_Option_Descriptor {
    if handle.is_null() {
        return ptr::null();
    }
    options::descriptor(option).map_or(ptr::null(), ptr::from_ref)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sane_v39ii_control_option(
    handle: SANE_Handle,
    option: SANE_Int,
    action: SANE_Action,
    value: *mut c_void,
    info: *mut SANE_Int,
) -> SANE_Status {
    guard(|| {
        // SAFETY: contrato do módulo.
        let handle = unsafe { handle_ref(handle) }?;
        let descriptor = options::descriptor(option).ok_or(SANE_STATUS_INVAL)?;
        if value.is_null() {
            return Err(SANE_STATUS_INVAL);
        }
        let flags = match action {
            SANE_ACTION_GET_VALUE => {
                let current = options::get(&handle.settings()?, option).ok_or(SANE_STATUS_INVAL)?;
                // SAFETY: o programa reserva `descriptor.size` bytes.
                unsafe { write_value(value, &current) };
                0
            }
            SANE_ACTION_SET_VALUE if descriptor.type_ == SANE_TYPE_STRING => {
                // SAFETY: o texto termina em nulo ou ocupa `descriptor.size` bytes.
                let text = unsafe { read_text(value.cast(), descriptor.size) };
                handle.change_settings(|s| options::set_text(s, option, &text))?
            }
            SANE_ACTION_SET_VALUE => {
                if descriptor.cap & SANE_CAP_SOFT_SELECT == 0 {
                    return Err(SANE_STATUS_INVAL);
                }
                // SAFETY: as demais opções alteráveis são de uma SANE_Word.
                let word = unsafe { value.cast::<SANE_Word>().read_unaligned() };
                handle.change_settings(|s| options::set_word(s, option, word))?
            }
            _ => return Err(SANE_STATUS_UNSUPPORTED),
        };
        // SAFETY: o SANE passa um ponteiro nulo ou válido para escrita.
        if let Some(info) = unsafe { info.as_mut() } {
            *info = flags;
        }
        Ok(())
    })
}

/// # Safety
///
/// `target` tem espaço para o tamanho declarado no descritor da opção.
unsafe fn write_value(target: *mut c_void, value: &Value) {
    match value {
        // SAFETY: garantido por quem chama.
        Value::Word(word) => unsafe { target.cast::<SANE_Word>().write_unaligned(*word) },
        Value::Text(text) => {
            let bytes = text.to_bytes_with_nul();
            // SAFETY: o descritor declara o tamanho do maior texto da lista.
            unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), target.cast(), bytes.len()) };
        }
    }
}

/// Copia o texto até o nulo ou até `size` bytes.
///
/// # Safety
///
/// Os bytes até o primeiro desses dois limites podem ser lidos.
unsafe fn read_text(source: *const u8, size: SANE_Int) -> Vec<u8> {
    (0..usize::try_from(size).unwrap_or(0))
        // SAFETY: take_while para no nulo, então nada depois dele é lido.
        .map(|offset| unsafe { source.add(offset).read() })
        .take_while(|&byte| byte != 0)
        .collect()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sane_v39ii_get_parameters(
    handle: SANE_Handle,
    parameters: *mut SANE_Parameters,
) -> SANE_Status {
    guard(|| {
        // SAFETY: contrato do módulo.
        let handle = unsafe { handle_ref(handle) }?;
        // SAFETY: o SANE passa um ponteiro nulo ou válido para escrita.
        let output = unsafe { parameters.as_mut() }.ok_or(SANE_STATUS_INVAL)?;
        *output = handle.parameters()?;
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sane_v39ii_start(handle: SANE_Handle) -> SANE_Status {
    // SAFETY: contrato do módulo.
    guard(|| unsafe { handle_ref(handle) }?.start())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sane_v39ii_read(
    handle: SANE_Handle,
    data: *mut SANE_Byte,
    max_length: SANE_Int,
    length: *mut SANE_Int,
) -> SANE_Status {
    guard(|| {
        // SAFETY: o SANE passa um ponteiro nulo ou válido para escrita.
        let length = unsafe { length.as_mut() }.ok_or(SANE_STATUS_INVAL)?;
        *length = 0;
        // SAFETY: contrato do módulo.
        let handle = unsafe { handle_ref(handle) }?;
        let capacity = usize::try_from(max_length).map_err(|_| SANE_STATUS_INVAL)?;
        if data.is_null() {
            return Err(SANE_STATUS_INVAL);
        }
        // SAFETY: `data` não é nulo e tem `max_length` bytes.
        let buffer = unsafe { slice::from_raw_parts_mut(data, capacity) };
        let count = handle.read(buffer)?;
        *length = SANE_Int::try_from(count).map_err(|_| SANE_STATUS_IO_ERROR)?;
        Ok(())
    })
}

/// Pode ser chamada de um tratador de sinal, então só marca um `AtomicBool`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sane_v39ii_cancel(handle: SANE_Handle) {
    // SAFETY: contrato do módulo.
    if let Ok(handle) = unsafe { handle_ref(handle) } {
        handle.cancel();
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sane_v39ii_set_io_mode(
    handle: SANE_Handle,
    non_blocking: SANE_Bool,
) -> SANE_Status {
    if handle.is_null() {
        SANE_STATUS_INVAL
    } else if non_blocking == SANE_FALSE {
        SANE_STATUS_GOOD
    } else {
        SANE_STATUS_UNSUPPORTED
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sane_v39ii_get_select_fd(
    _handle: SANE_Handle,
    _fd: *mut SANE_Int,
) -> SANE_Status {
    SANE_STATUS_UNSUPPORTED
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODE: SANE_Int = 3;

    #[test]
    fn a_panic_becomes_a_sane_error() {
        assert_eq!(guard(|| panic!("forçado")), SANE_STATUS_IO_ERROR);
        assert_eq!(guard(|| Ok(())), SANE_STATUS_GOOD);
    }

    #[test]
    fn null_pointers_are_refused() {
        let null = ptr::null_mut();
        // SAFETY: a função recusa ponteiros nulos sem ler nada.
        unsafe {
            assert_eq!(sane_v39ii_init(ptr::null_mut(), None), SANE_STATUS_GOOD);
            assert_eq!(
                sane_v39ii_get_devices(ptr::null_mut(), 0),
                SANE_STATUS_INVAL
            );
            assert_eq!(
                sane_v39ii_open(c"".as_ptr(), ptr::null_mut()),
                SANE_STATUS_INVAL
            );
            assert_eq!(sane_v39ii_start(null), SANE_STATUS_INVAL);
            assert_eq!(
                sane_v39ii_get_parameters(null, ptr::null_mut()),
                SANE_STATUS_INVAL
            );
            assert_eq!(
                sane_v39ii_read(null, ptr::null_mut(), 1, ptr::null_mut()),
                SANE_STATUS_INVAL
            );
            assert!(sane_v39ii_get_option_descriptor(null, 0).is_null());
            sane_v39ii_cancel(null);
            sane_v39ii_close(null);
        }
    }

    #[test]
    fn options_round_trip_through_the_c_interface() {
        let handle: SANE_Handle = Box::into_raw(Box::new(Handle::new(Device::Simulated))).cast();
        let control = |action, value: *mut c_void| {
            let mut info = -1;
            // SAFETY: o handle está aberto e os buffers têm o tamanho da opção.
            let status =
                unsafe { sane_v39ii_control_option(handle, MODE, action, value, &mut info) };
            (status, info)
        };

        let mut gray = *b"Gray\0";
        assert_eq!(
            control(SANE_ACTION_SET_VALUE, gray.as_mut_ptr().cast()),
            (SANE_STATUS_GOOD, SANE_INFO_RELOAD_PARAMS)
        );
        let mut current = [0xff_u8; 8];
        assert_eq!(
            control(SANE_ACTION_GET_VALUE, current.as_mut_ptr().cast()),
            (SANE_STATUS_GOOD, 0)
        );
        assert_eq!(&current[..5], b"Gray\0");
        assert_eq!(
            control(SANE_ACTION_SET_AUTO, current.as_mut_ptr().cast()).0,
            SANE_STATUS_UNSUPPORTED
        );

        // SAFETY: fechado uma única vez.
        unsafe { sane_v39ii_close(handle) };
    }
}
