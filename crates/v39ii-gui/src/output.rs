use std::fs::File;
use std::path::{Path, PathBuf};
use std::{env, fs, io, process};

const PREFIX: &str = "digitalizacao-";

/// Arquivo ainda sem nome definitivo, apagado quando ninguém mais o usa.
///
/// Fica na pasta de cache, e não em `/tmp`, que pode estar na memória: uma
/// página em 2400 dpi passa de 600 MB.
pub struct TempImage(PathBuf);

impl TempImage {
    /// Cria um PNG vazio com um nome livre.
    pub fn new() -> io::Result<Self> {
        Self::with_extension("png")
    }

    pub fn with_extension(extension: &str) -> io::Result<Self> {
        let folder = cache_folder()?;
        fs::create_dir_all(&folder)?;
        for number in 1.. {
            let path = folder.join(format!("{PREFIX}{}-{number}.{extension}", process::id()));
            match File::create_new(&path) {
                Ok(_) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::other("sem nome livre na pasta de cache"))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempImage {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Apaga o que sobrou de uma janela que foi encerrada à força.
pub fn remove_leftovers() {
    let Ok(entries) = cache_folder().and_then(fs::read_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let owner = name
            .to_str()
            .and_then(|name| name.strip_prefix(PREFIX))
            .and_then(|rest| rest.split('-').next())
            .and_then(|pid| pid.parse::<u32>().ok());
        if owner.is_some_and(|pid| !Path::new("/proc").join(pid.to_string()).exists()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn cache_folder() -> io::Result<PathBuf> {
    env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::home_dir().map(|home| home.join(".cache")))
        .map(|cache| cache.join("v39ii-gui"))
        .ok_or_else(|| io::Error::other("a pasta pessoal não foi encontrada"))
}

/// Pasta das digitalizações. Só é criada na hora de salvar.
pub fn default_folder() -> PathBuf {
    let home = env::home_dir().unwrap_or_default();
    ["Documentos", "Documents"]
        .map(|name| home.join(name))
        .into_iter()
        .find(|path| path.is_dir())
        .unwrap_or(home)
        .join("Digitalizações")
}

/// Onde ficam os perfis alterados.
pub fn config_folder() -> io::Result<PathBuf> {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::home_dir().map(|home| home.join(".config")))
        .map(|config| config.join("v39ii-gui"))
        .ok_or_else(|| io::Error::other("a pasta pessoal não foi encontrada"))
}

/// Troca a pasta pessoal por `~`.
pub fn short_path(path: &Path) -> String {
    match env::home_dir().and_then(|home| path.strip_prefix(home).ok().map(Path::to_owned)) {
        Some(rest) => Path::new("~").join(rest).display().to_string(),
        None => path.display().to_string(),
    }
}

/// Primeiro caminho livre na pasta: `digitalizacao-1.pdf`, `digitalizacao-2.pdf`…
pub fn free_path(folder: &Path, extension: &str) -> PathBuf {
    (1..)
        .map(|number| folder.join(format!("{PREFIX}{number}.{extension}")))
        .find(|path| !path.exists())
        .unwrap_or_default()
}

/// `nota.png`, `nota-2.png`, `nota-3.png`… para as páginas de um documento.
pub fn numbered(path: &Path, number: usize) -> PathBuf {
    if number == 1 {
        return path.to_owned();
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!("{stem}-{number}.{extension}"))
}

/// Escreve ao lado e só então troca o nome, para nunca deixar um arquivo pela
/// metade com o nome escolhido.
pub fn write_whole(
    destination: &Path,
    write: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let mut partial = destination.as_os_str().to_owned();
    partial.push(format!(".{}.part", process::id()));
    let partial = PathBuf::from(partial);
    let written = write(&partial).and_then(|()| fs::rename(&partial, destination));
    if written.is_err() {
        let _ = fs::remove_file(&partial);
    }
    written
}

/// Garante a extensão do formato.
///
/// O diálogo só confirma a troca do nome que a pessoa digitou. Se o nome com a
/// extensão já existir, recusa em vez de apagar o arquivo sem perguntar.
pub fn with_extension(chosen: PathBuf, extension: &str) -> Result<PathBuf, String> {
    let same = |found: &std::ffi::OsStr| {
        found.eq_ignore_ascii_case(extension)
            || (extension == "jpg" && found.eq_ignore_ascii_case("jpeg"))
    };
    if chosen.extension().is_some_and(same) {
        return Ok(chosen);
    }
    let mut name = chosen.into_os_string();
    name.push(".");
    name.push(extension);
    let path = PathBuf::from(name);
    if path.exists() {
        return Err(format!("{} já existe. Escolha outro nome.", path.display()));
    }
    Ok(path)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder = env::temp_dir().join(format!("v39ii-gui-{name}-{}", process::id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn suggests_a_free_name_and_never_replaces_silently() {
        let folder = folder("nomes");
        let first = folder.join("digitalizacao-1.pdf");
        assert_eq!(free_path(&folder, "pdf"), first);
        fs::write(&first, "").unwrap();
        assert_eq!(
            free_path(&folder, "pdf"),
            folder.join("digitalizacao-2.pdf")
        );

        assert!(with_extension(folder.join("digitalizacao-1"), "pdf").is_err());
        let accepted = |name: &str, extension| with_extension(folder.join(name), extension);
        assert_eq!(accepted("a.JPEG", "jpg").unwrap(), folder.join("a.JPEG"));
        assert_eq!(accepted("b.v2", "png").unwrap(), folder.join("b.v2.png"));
        assert_eq!(numbered(&first, 3), folder.join("digitalizacao-1-3.pdf"));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn failed_write_leaves_nothing_behind() {
        let folder = folder("salvar");
        let destination = folder.join("a.pdf");
        let failed = write_whole(&destination, |path| {
            fs::write(path, "metade")?;
            Err(io::Error::other("disco cheio"))
        });
        assert!(failed.is_err());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        write_whole(&destination, |path| fs::write(path, "tudo")).unwrap();
        assert_eq!(fs::read(&destination).unwrap(), b"tudo");
        fs::remove_dir_all(folder).unwrap();
    }
}
