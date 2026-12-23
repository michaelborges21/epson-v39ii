use std::path::{Path, PathBuf};
use std::{env, fmt, fs};

use sha2::{Digest, Sha256};

use crate::Error;

const NAME: &str = "esfw0282.bin";
const SHA256: &str = "a5b7116dc25f49962354261f7504f944d855723eff954b9d16ab2796e8c9eb64";

/// Firmware da Epson, já conferido. Nunca acompanha o driver.
pub struct Firmware {
    pub(crate) header: Vec<u8>,
    pub(crate) body: Vec<u8>,
}

impl fmt::Debug for Firmware {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Firmware({} bytes)", self.body.len())
    }
}

impl Firmware {
    /// Procura o arquivo em `~/v39ii-firmware` e na pasta do Epson Scan 2.
    ///
    /// # Errors
    ///
    /// [`Error::FirmwareNotFound`] se não estiver em nenhuma das duas.
    pub fn find() -> Result<PathBuf, Error> {
        env::home_dir()
            .map(|home| home.join("v39ii-firmware").join(NAME))
            .into_iter()
            .chain([Path::new("/usr/share/epsonscan2").join(NAME)])
            .find(|path| path.is_file())
            .ok_or(Error::FirmwareNotFound)
    }

    /// Lê o arquivo e confere o SHA-256 com o do firmware visto na gravação.
    ///
    /// # Errors
    ///
    /// [`Error::FirmwareUnreadable`] ou [`Error::FirmwareMismatch`].
    pub fn load(path: &Path) -> Result<Self, Error> {
        let file = fs::read(path).map_err(|source| Error::FirmwareUnreadable {
            path: path.to_owned(),
            source,
        })?;
        let digest: String = Sha256::digest(&file)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        if digest != SHA256 {
            return Err(Error::FirmwareMismatch {
                path: path.to_owned(),
            });
        }
        // O hash já garante o tamanho de 65.793 bytes.
        Ok(Self {
            header: file[0x4C..0x50].to_vec(),
            body: file[0x100..0x10100].to_vec(),
        })
    }

    /// Soma dos bytes, módulo 256.
    pub(crate) fn checksum(&self) -> u8 {
        self.body
            .iter()
            .fold(0, |sum, byte| sum.wrapping_add(*byte))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn refuses_a_file_that_is_not_the_firmware() {
        let path = env::temp_dir().join(format!("v39ii-fw-{}", std::process::id()));
        fs::write(&path, vec![0; 65_793]).unwrap();
        let result = Firmware::load(&path);
        fs::remove_file(&path).unwrap();
        assert!(matches!(result, Err(Error::FirmwareMismatch { .. })));
    }
}
