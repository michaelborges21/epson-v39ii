use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fmt, fs, thread};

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
        own_copy()
            .into_iter()
            .chain([installed_by_epson()])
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
        check(&file, path)?;
        // O hash já garante o tamanho de 65.793 bytes.
        Ok(Self {
            header: file[0x4C..0x50].to_vec(),
            body: file[0x100..0x10100].to_vec(),
        })
    }

    /// Guarda em `~/v39ii-firmware` uma cópia conferida do firmware.
    ///
    /// `source` pode ser o pacote baixado da Epson (`.deb.tar.gz`), um `.deb`
    /// dele ou o próprio `esfw0282.bin`. Nada do pacote é instalado nem
    /// executado. Sem `source`, usa o Epson Scan 2 instalado ou procura o pacote
    /// em `~/Downloads`.
    ///
    /// # Errors
    ///
    /// Os de [`Firmware::load`], [`Error::PackageNotFound`],
    /// [`Error::PackageUnreadable`], [`Error::FirmwareNotInPackage`] ou
    /// [`Error::FirmwareNotSaved`].
    pub fn install(source: Option<&Path>) -> Result<PathBuf, Error> {
        let source = source
            .map(Path::to_owned)
            .or_else(|| Some(installed_by_epson()).filter(|path| path.is_file()))
            .or_else(|| newest_package(&env::home_dir()?.join("Downloads")))
            .ok_or(Error::PackageNotFound)?;
        let file = extract(&source)?;
        check(&file, &source)?;

        let target = own_copy().ok_or(Error::FirmwareNotFound)?;
        save(&target, &file).map_err(|source| Error::FirmwareNotSaved {
            path: target.clone(),
            source,
        })?;
        Ok(target)
    }

    /// Soma dos bytes, módulo 256.
    pub(crate) fn checksum(&self) -> u8 {
        self.body
            .iter()
            .fold(0, |sum, byte| sum.wrapping_add(*byte))
    }
}

fn own_copy() -> Option<PathBuf> {
    env::home_dir().map(|home| home.join("v39ii-firmware").join(NAME))
}

fn installed_by_epson() -> PathBuf {
    Path::new("/usr/share/epsonscan2").join(NAME)
}

fn check(file: &[u8], path: &Path) -> Result<(), Error> {
    let digest: String = Sha256::digest(file)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if digest == SHA256 {
        Ok(())
    } else {
        Err(Error::FirmwareMismatch {
            path: path.to_owned(),
        })
    }
}

/// Grava ao lado e troca o nome no fim, para nunca deixar um arquivo pela metade.
fn save(target: &Path, file: &[u8]) -> io::Result<()> {
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder)?;
    }
    let partial = target.with_extension("parcial");
    fs::write(&partial, file)?;
    fs::rename(&partial, target)
}

/// O pacote da Epson mais recente da pasta, pela data do arquivo.
fn newest_package(folder: &Path) -> Option<PathBuf> {
    fs::read_dir(folder)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.starts_with("epsonscan2-bundle-") && name.ends_with(".deb.tar.gz")
        })
        .max_by_key(|entry| entry.metadata().and_then(|data| data.modified()).ok())
        .map(|entry| entry.path())
}

/// Lê só o firmware de dentro do pacote, sem extrair os outros arquivos.
fn extract(source: &Path) -> Result<Vec<u8>, Error> {
    let unreadable = |cause| Error::PackageUnreadable {
        path: source.to_owned(),
        source: cause,
    };
    let content = fs::read(source).map_err(unreadable)?;
    let found = if content.starts_with(b"!<arch>") {
        from_deb(&content).map_err(unreadable)?
    } else if content.starts_with(&[0x1F, 0x8B]) {
        from_bundle(&content).map_err(unreadable)?
    } else {
        // Nem .deb nem .tar.gz: só pode ser o próprio firmware, e o hash decide.
        Some(content)
    };
    found.ok_or_else(|| Error::FirmwareNotInPackage {
        path: source.to_owned(),
    })
}

fn from_bundle(bundle: &[u8]) -> io::Result<Option<Vec<u8>>> {
    for deb in members(bundle, "-tzf", ".deb")? {
        let deb = pipe("tar", &["-xzOf", "-", "--no-wildcards", "--", &deb], bundle)?;
        if let Some(file) = from_deb(&deb)? {
            return Ok(Some(file));
        }
    }
    Ok(None)
}

fn from_deb(deb: &[u8]) -> io::Result<Option<Vec<u8>>> {
    // O dpkg-deb do Ubuntu 26.04 (1.23) recusa a entrada padrão: compara o
    // tamanho do pacote com o do pipe, que é zero. O arquivo se apaga sozinho.
    let copy = TempCopy::new(deb)?;
    let files = pipe(
        "dpkg-deb",
        &["--fsys-tarfile", &copy.0.to_string_lossy()],
        &[],
    )?;
    let suffix = format!("/{NAME}");
    match members(&files, "-tf", &suffix)?.first() {
        Some(name) => pipe("tar", &["-xOf", "-", "--no-wildcards", "--", name], &files).map(Some),
        None => Ok(None),
    }
}

/// Arquivo na pasta temporária, apagado ao sair de uso.
struct TempCopy(PathBuf);

impl TempCopy {
    fn new(content: &[u8]) -> io::Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!("v39ii-{}-{number}.deb", std::process::id()));
        // Falha se o nome já existir, em vez de seguir um link de outro usuário.
        let mut file = fs::File::create_new(&path)?;
        let copy = Self(path);
        file.write_all(content)?;
        Ok(copy)
    }
}

impl Drop for TempCopy {
    fn drop(&mut self) {
        // Sem o que fazer se falhar: o sistema limpa a pasta temporária.
        let _ = fs::remove_file(&self.0);
    }
}

/// Nomes dentro do `tar` que terminam em `suffix`.
fn members(archive: &[u8], list: &str, suffix: &str) -> io::Result<Vec<String>> {
    let names = pipe("tar", &[list, "-"], archive)?;
    Ok(String::from_utf8_lossy(&names)
        .lines()
        .filter(|name| name.ends_with(suffix))
        .map(str::to_owned)
        .collect())
}

/// Roda um programa do sistema com `input` na entrada e devolve o que ele escreveu.
fn pipe(program: &str, args: &[&str], input: &[u8]) -> io::Result<Vec<u8>> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| io::Error::new(error.kind(), format!("{program}: {error}")))?;
    let stdin = child.stdin.take();
    let output = thread::scope(|scope| {
        // Em outra thread: o programa já responde antes de ler tudo.
        scope.spawn(move || {
            // Se ele parar de ler, o código de saída abaixo conta o motivo.
            stdin.map(|mut stdin| stdin.write_all(input))
        });
        child.wait_with_output()
    })?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        let message = String::from_utf8_lossy(&output.stderr);
        Err(io::Error::other(format!("{program}: {}", message.trim())))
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

    /// Pasta própria do teste, com um pacote no formato do da Epson.
    fn bundle(test: &str, file_name: &str) -> (PathBuf, PathBuf) {
        let folder = env::temp_dir().join(format!("v39ii-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let bundle = folder.join("epsonscan2-bundle-1.x86_64.deb.tar.gz");
        for (deb, name) in [("core", "leia-me.txt"), ("plugin", file_name)] {
            let root = folder.join(deb);
            let files = root.join("usr/share/epsonscan2");
            fs::create_dir_all(root.join("DEBIAN")).unwrap();
            fs::create_dir_all(&files).unwrap();
            fs::write(
                root.join("DEBIAN/control"),
                format!(
                    "Package: {deb}\nVersion: 1\nArchitecture: all\nMaintainer: x\nDescription: x\n"
                ),
            )
            .unwrap();
            fs::write(files.join(name), b"conteudo").unwrap();
            let output = folder.join("pacote").join(deb);
            fs::create_dir_all(&output).unwrap();
            run(Command::new("dpkg-deb")
                .arg("--build")
                .arg(&root)
                .arg(output.join(format!("{deb}.deb"))));
        }
        run(Command::new("tar")
            .arg("-czf")
            .arg(&bundle)
            .arg("-C")
            .arg(&folder)
            .arg("pacote"));
        (folder, bundle)
    }

    fn run(command: &mut Command) {
        assert!(command.output().unwrap().status.success());
    }

    #[test]
    fn extracts_the_firmware_from_the_second_deb_of_the_bundle() {
        let (folder, bundle) = bundle("extrai", NAME);
        let found = extract(&bundle);
        let newest = newest_package(&folder);
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(found.unwrap(), b"conteudo");
        assert_eq!(newest, Some(bundle));
    }

    #[test]
    fn says_when_the_package_has_no_firmware() {
        let (folder, bundle) = bundle("sem", "outro.bin");
        let found = extract(&bundle);
        fs::remove_dir_all(&folder).unwrap();
        assert!(matches!(found, Err(Error::FirmwareNotInPackage { .. })));
    }

    #[test]
    fn says_when_the_package_is_damaged() {
        let path = env::temp_dir().join(format!("v39ii-ruim-{}", std::process::id()));
        fs::write(&path, [0x1F, 0x8B, 0, 0]).unwrap();
        let found = extract(&path);
        fs::remove_file(&path).unwrap();
        assert!(matches!(found, Err(Error::PackageUnreadable { .. })));
    }
}
