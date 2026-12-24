use std::path::{Path, PathBuf};
use std::{env, fs, io, process};

const PREFIX: &str = "digitalizacao-";

/// Arquivo ainda sem nome definitivo, apagado quando ninguém mais o usa.
///
/// Fica na pasta de cache, e não em `/tmp`, que pode estar na memória: uma
/// página em 2400 dpi passa de 600 MB.
pub struct TempImage(PathBuf);

impl TempImage {
    /// Escolhe um nome livre. Não cria o arquivo.
    pub fn new() -> io::Result<Self> {
        let folder = cache_folder()?;
        fs::create_dir_all(&folder)?;
        let path = (1..)
            .map(|number| folder.join(format!("{PREFIX}{}-{number}.png", process::id())))
            .find(|path| !path.exists())
            .ok_or_else(|| io::Error::other("sem nome livre na pasta de cache"))?;
        Ok(Self(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Leva a imagem ao destino. Se falhar, a imagem continua aqui.
    pub fn save(&self, destination: &Path) -> io::Result<()> {
        if fs::rename(&self.0, destination).is_ok() {
            return Ok(());
        }
        // Outro disco: copia ao lado e só então troca o nome, para nunca deixar
        // um arquivo pela metade com o nome escolhido.
        let mut partial = destination.as_os_str().to_owned();
        partial.push(format!(".{}.part", process::id()));
        let partial = PathBuf::from(partial);
        let copied = fs::copy(&self.0, &partial).and_then(|_| fs::rename(&partial, destination));
        if copied.is_err() {
            let _ = fs::remove_file(&partial);
        }
        copied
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

/// Pasta sugerida na primeira vez.
pub fn default_folder() -> PathBuf {
    let home = env::home_dir().unwrap_or_default();
    ["Imagens", "Pictures"]
        .map(|name| home.join(name))
        .into_iter()
        .find(|path| path.is_dir())
        .unwrap_or(home)
}

/// Primeiro nome livre na pasta: `digitalizacao-1.png`, `digitalizacao-2.png`…
pub fn suggested_name(folder: &Path) -> String {
    (1..)
        .map(|number| format!("{PREFIX}{number}.png"))
        .find(|name| !folder.join(name).exists())
        .unwrap_or_default()
}

/// Garante a extensão `.png`.
///
/// O diálogo só confirma a troca do nome que a pessoa digitou. Se o nome com a
/// extensão já existir, recusa em vez de apagar o arquivo sem perguntar.
pub fn with_extension(chosen: PathBuf) -> Result<PathBuf, String> {
    if chosen
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
    {
        return Ok(chosen);
    }
    let mut name = chosen.into_os_string();
    name.push(".png");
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
        assert_eq!(suggested_name(&folder), "digitalizacao-1.png");
        fs::write(folder.join("digitalizacao-1.png"), "").unwrap();
        assert_eq!(suggested_name(&folder), "digitalizacao-2.png");

        assert!(with_extension(folder.join("digitalizacao-1")).is_err());
        assert_eq!(
            with_extension(folder.join("a.PNG")).unwrap(),
            folder.join("a.PNG")
        );
        assert_eq!(
            with_extension(folder.join("nota.v2")).unwrap(),
            folder.join("nota.v2.png")
        );
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn failed_save_keeps_the_image() {
        let folder = folder("salvar");
        let image = TempImage(folder.join("origem.png"));
        fs::write(image.path(), "imagem").unwrap();

        assert!(image.save(&folder.join("não existe/a.png")).is_err());
        assert!(image.path().exists());

        let destination = folder.join("destino.png");
        image.save(&destination).unwrap();
        drop(image);
        assert_eq!(fs::read(&destination).unwrap(), b"imagem");
        fs::remove_dir_all(folder).unwrap();
    }
}
