use std::env;
use std::ffi::{CStr, CString};
use std::io::Read;
use std::ptr;

use tracing::warn;
use v39ii_core::{Error, ScanSettings, Scanner, ScannerInfo, SimulatedScan, find_scanners};

use crate::sys::SANE_Device;

const SIMULATED: &CStr = c"simulated";

/// O que um handle aberto controla.
pub enum Device {
    /// Scanner real, com a interface USB reservada.
    Usb(Scanner),
    /// Imagem de teste, sem USB.
    Simulated,
}

impl Device {
    /// Abre pelo nome que [`DeviceList`] publicou. Nome vazio abre o primeiro.
    pub fn open(name: &CStr) -> Result<Self, Error> {
        if simulation_enabled() && (name.is_empty() || name == SIMULATED) {
            return Ok(Self::Simulated);
        }
        find_scanners()?
            .iter()
            .find(|scanner| name.is_empty() || usb_name(scanner).as_bytes() == name.to_bytes())
            .ok_or(Error::NotFound)?
            .open()
            .map(Self::Usb)
    }

    pub fn start_scan(&self, settings: &ScanSettings) -> Result<Box<dyn Read + Send>, Error> {
        match self {
            Self::Usb(scanner) => scanner.start_scan(settings),
            Self::Simulated => Ok(Box::new(SimulatedScan::new(*settings))),
        }
    }
}

/// Lista no formato do SANE: um vetor de ponteiros terminado em nulo.
pub struct DeviceList {
    pointers: Vec<*const SANE_Device>,
    // Os ponteiros acima e os de cada SANE_Device apontam para estes dois.
    _devices: Vec<SANE_Device>,
    _names: Vec<CString>,
}

// SAFETY: os ponteiros só levam a dados estáticos ou da própria lista, que não
// mudam depois de criados.
unsafe impl Send for DeviceList {}

impl DeviceList {
    pub fn detect() -> Self {
        let scanners = find_scanners().unwrap_or_else(|error| {
            warn!("{error}");
            Vec::new()
        });
        let names = scanners
            .iter()
            .filter_map(|scanner| CString::new(usb_name(scanner)).ok())
            .collect();
        Self::new(names, simulation_enabled())
    }

    fn new(names: Vec<CString>, simulated: bool) -> Self {
        let device = |name: &CStr, model: &'static CStr| SANE_Device {
            name: name.as_ptr(),
            vendor: c"Epson".as_ptr(),
            model: model.as_ptr(),
            type_: c"flatbed scanner".as_ptr(),
        };
        let devices: Vec<_> = simulated
            .then(|| device(SIMULATED, c"V39 II simulado"))
            .into_iter()
            .chain(names.iter().map(|name| device(name, c"Perfection V39 II")))
            .collect();
        let pointers = devices
            .iter()
            .map(ptr::from_ref)
            .chain([ptr::null()])
            .collect();
        Self {
            pointers,
            _devices: devices,
            _names: names,
        }
    }

    /// Vale enquanto a lista existir.
    pub fn as_ptr(&self) -> *const *const SANE_Device {
        self.pointers.as_ptr()
    }
}

fn usb_name(scanner: &ScannerInfo) -> String {
    format!("usb:{:03}:{:03}", scanner.bus(), scanner.address())
}

fn simulation_enabled() -> bool {
    env::var_os("V39II_SIMULATE").is_some_and(|value| !value.is_empty() && value != "0")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_is_null_terminated_and_survives_a_move() {
        let list = Box::new(DeviceList::new(vec![c"usb:001:015".to_owned()], true));
        // SAFETY: a lista tem dois aparelhos e o nulo final, e continua viva.
        unsafe {
            let first = &**list.as_ptr();
            let second = &**list.as_ptr().add(1);
            assert_eq!(CStr::from_ptr(first.name), SIMULATED);
            assert_eq!(CStr::from_ptr(second.name), c"usb:001:015");
            assert_eq!(CStr::from_ptr(second.model), c"Perfection V39 II");
            assert!((*list.as_ptr().add(2)).is_null());
        }
    }
}
