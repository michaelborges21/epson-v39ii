//! Abre uma mensagem nova com o arquivo anexado.

use std::io;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Tempo para o `xdg-email` avisar que não achou um programa de e-mail.
const LIMIT: Duration = Duration::from_secs(3);

/// Só garante que o programa de e-mail foi chamado: nenhum deles avisa se
/// aceitou o anexo.
pub fn compose(file: &Path) -> io::Result<()> {
    let mut command = Command::new("xdg-email");
    command
        .args(["--utf8", "--subject", "Digitalização", "--attach"])
        .arg(file);
    launch(command)
}

/// Com o Thunderbird fechado, o `xdg-email` só termina quando ele for fechado.
/// Por isso, passado o limite, a mensagem é dada como aberta.
fn launch(mut command: Command) -> io::Result<()> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    while start.elapsed() < LIMIT {
        if let Some(status) = child.try_wait()? {
            return if status.success() {
                Ok(())
            } else {
                Err(io::Error::other("nenhum programa de e-mail respondeu"))
            };
        }
        thread::sleep(Duration::from_millis(50));
    }
    thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_a_failure_and_does_not_wait_for_the_mail_program() {
        assert!(launch(Command::new("false")).is_err());
        let mut slow = Command::new("sleep");
        slow.arg("6");
        let start = Instant::now();
        assert!(launch(slow).is_ok());
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
