//! Impressão pelo CUPS, com os programas `lpstat` e `lp`.

use std::path::Path;
use std::process::{Command, Output};
use std::{fmt, io};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Faltam os programas do CUPS.
    NotInstalled,
    NoPrinter,
    /// Há várias, e nenhuma é a padrão.
    NoDefault,
    Failed(String),
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInstalled => f.write_str("o sistema de impressão não está instalado"),
            Self::NoPrinter => f.write_str("nenhuma impressora instalada neste computador"),
            Self::NoDefault => f.write_str("há várias impressoras e nenhuma é a padrão"),
            Self::Failed(reason) => write!(f, "a impressão falhou: {reason}"),
        }
    }
}

impl Problem {
    pub fn hint(&self) -> Option<&'static str> {
        match self {
            Self::NotInstalled => Some("rode sudo apt install cups"),
            Self::NoPrinter => Some("adicione uma nas configurações do sistema, em Impressoras"),
            Self::NoDefault => {
                Some("escolha a padrão nas configurações do sistema, em Impressoras")
            }
            Self::Failed(_) => None,
        }
    }
}

/// A impressora padrão ou, sem padrão, a única que existir.
pub fn printer() -> Result<String, Problem> {
    if let Some(name) = default_name(&run(Command::new("lpstat").arg("-d"))?) {
        return Ok(name);
    }
    only_one(&run(Command::new("lpstat").arg("-e"))?)
}

/// Põe o arquivo na fila e devolve o nome da impressora. O CUPS guarda uma cópia,
/// então o arquivo já pode ser apagado.
pub fn send(file: &Path) -> Result<String, Problem> {
    let printer = printer()?;
    // Só reduz o que não cabe na folha: um RG sai no tamanho de um RG.
    run(Command::new("lp")
        .args(["-d", &printer, "-t", "Digitalização"])
        .args(["-o", "print-scaling=auto-fit", "--"])
        .arg(file))?;
    Ok(printer)
}

fn run(command: &mut Command) -> Result<String, Problem> {
    // Em inglês, para reconhecer a resposta.
    let Output {
        status,
        stdout,
        stderr,
    } = command
        .env("LC_ALL", "C")
        .output()
        .map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => Problem::NotInstalled,
            _ => Problem::Failed(error.to_string()),
        })?;
    if status.success() {
        Ok(String::from_utf8_lossy(&stdout).into_owned())
    } else {
        let reason = String::from_utf8_lossy(&stderr);
        Err(Problem::Failed(reason.trim().to_owned()))
    }
}

fn default_name(answer: &str) -> Option<String> {
    answer
        .lines()
        .find_map(|line| line.strip_prefix("system default destination: "))
        .map(|name| name.trim().to_owned())
}

fn only_one(answer: &str) -> Result<String, Problem> {
    let mut names = answer.lines().filter(|line| !line.trim().is_empty());
    match (names.next(), names.next()) {
        (Some(name), None) => Ok(name.trim().to_owned()),
        (Some(_), Some(_)) => Err(Problem::NoDefault),
        _ => Err(Problem::NoPrinter),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_the_default_printer_and_accepts_a_single_one() {
        let named = |name: &str| Some(name.to_owned());
        assert_eq!(
            default_name("system default destination: HP_1\n"),
            named("HP_1")
        );
        assert_eq!(default_name("no system default destination\n"), None);
        assert_eq!(only_one("HP_1\n"), Ok("HP_1".to_owned()));
        assert_eq!(only_one(""), Err(Problem::NoPrinter));
        assert_eq!(only_one("A\nB\n"), Err(Problem::NoDefault));
    }
}
