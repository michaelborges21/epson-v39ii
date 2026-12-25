//! Quem fala com o scanner em cada momento: a digitalização ou a leitura dos
//! botões da frente.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use iced::futures::Stream;
use iced::futures::channel::mpsc;
use tracing::debug;
use v39ii_core::{Button, Error, Firmware, find_scanners, simulation_enabled};

/// Um toque curto dura cerca de meio segundo.
const POLL: Duration = Duration::from_millis(250);

/// Barramento e endereço, que mudam quando o cabo é religado.
type Address = (u8, u8);

/// O que já se sabe do scanner ligado agora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Link {
    /// O próximo toque lido pode ser antigo: o scanner guarda o último.
    Unread,
    Watching(Address),
    /// Deu erro. Nada mais é perguntado até o cabo ser religado.
    Failed(Address),
}

static LINK: Mutex<Link> = Mutex::new(Link::Unread);

/// Reserva o scanner para uma digitalização, ou para sair sem interromper uma
/// conversa. Espera a leitura dos botões em curso, que na primeira vez pode
/// incluir os 10 segundos do firmware.
pub struct Reserved(MutexGuard<'static, Link>);

pub fn reserve() -> Reserved {
    Reserved(lock())
}

fn lock() -> MutexGuard<'static, Link> {
    LINK.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Drop for Reserved {
    /// Um toque dado durante a digitalização não começa outra.
    fn drop(&mut self) {
        if matches!(*self.0, Link::Watching(_)) {
            *self.0 = Link::Unread;
        }
    }
}

/// Botões apertados enquanto a janela está aberta.
///
/// O scanner só fica aberto durante cada pergunta, para o simple-scan e o
/// `v39ii-cli` poderem usá-lo com a janela aberta.
pub fn buttons() -> impl Stream<Item = Button> {
    let (sender, receiver) = mpsc::unbounded();
    if !simulation_enabled() {
        thread::spawn(move || {
            while !sender.is_closed() {
                if let Some(button) = poll(&mut lock()) {
                    let _ = sender.unbounded_send(button);
                }
                thread::sleep(POLL);
            }
        });
    }
    receiver
}

fn poll(link: &mut Link) -> Option<Button> {
    let found = find_scanners().ok()?;
    let Some(scanner) = found.first() else {
        *link = Link::Unread;
        return None;
    };
    let address = (scanner.bus(), scanner.address());
    if *link == Link::Failed(address) {
        return None;
    }
    let pressed = scanner.open().and_then(|scanner| {
        // Sem firmware, o scanner não responde sobre os botões.
        scanner.start_firmware(&Firmware::load(&Firmware::find()?)?)?;
        scanner.pressed_button()
    });
    next(link, address, pressed)
}

/// Decide se o toque é novo e se dá para continuar perguntando.
fn next(
    link: &mut Link,
    address: Address,
    pressed: Result<Option<Button>, Error>,
) -> Option<Button> {
    match pressed {
        Ok(button) => {
            let is_new = *link == Link::Watching(address);
            *link = Link::Watching(address);
            button.filter(|_| is_new)
        }
        // Outro programa está usando. Pode ter sobrado um toque dessa hora.
        Err(Error::Busy) => {
            *link = Link::Unread;
            None
        }
        Err(error) => {
            debug!("botões desligados até o cabo ser religado: {error}");
            *link = Link::Failed(address);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_old_presses_and_stops_after_an_error() {
        const HERE: Address = (1, 5);
        let press = || Ok(Some(Button::Pdf));
        let mut link = Link::Unread;
        assert_eq!(next(&mut link, HERE, press()), None);
        assert_eq!(next(&mut link, HERE, press()), Some(Button::Pdf));
        assert_eq!(next(&mut link, HERE, Err(Error::Busy)), None);
        assert_eq!(next(&mut link, HERE, press()), None);
        // Religado, o scanner muda de endereço.
        assert_eq!(next(&mut link, (1, 6), press()), None);
        assert_eq!(next(&mut link, (1, 6), Err(Error::Interrupted)), None);
        assert_eq!(link, Link::Failed((1, 6)));
    }

    #[test]
    fn a_scan_discards_the_press_made_during_it_but_not_a_failure() {
        for (before, after) in [
            (Link::Watching((1, 5)), Link::Unread),
            (Link::Failed((1, 5)), Link::Failed((1, 5))),
        ] {
            *lock() = before;
            drop(reserve());
            assert_eq!(*lock(), after);
        }
    }
}
