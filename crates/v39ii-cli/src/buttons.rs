//! Teste guiado dos botões: compara as respostas do scanner com e sem um botão
//! apertado. Só repete consultas que o Epson Scan 2 faz com o carro parado.

use std::collections::BTreeSet;
use std::io::{self, Write};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, ensure};
use v39ii_core::{Firmware, IdleReply, Scanner};

const BUTTONS: usize = 4;
const STEP: Duration = Duration::from_secs(6);
const POLL: Duration = Duration::from_millis(50);

/// Respostas distintas vistas em uma etapa.
type Seen = BTreeSet<(&'static str, Vec<u8>)>;

pub fn run(scanner: &Scanner, firmware: &Firmware) -> Result<()> {
    println!("Preparando o scanner. O carro não se move neste teste.");
    scanner.start_firmware(firmware)?;

    prompt("Não aperte nenhum botão. Tecle Enter para começar.")?;
    let resting = observe(scanner)?;
    print_seen("Sem apertar", &resting);

    let mut found = 0;
    for button in 1..=BUTTONS {
        prompt(&format!(
            "\nTecle Enter e, em seguida, aperte e solte 3 vezes, devagar, \
             o botão {button} (contando da esquerda)."
        ))?;
        let news = &observe(scanner)? - &resting;
        if news.is_empty() {
            println!("Botão {button}: nenhuma mudança");
        } else {
            found += 1;
            print_seen(&format!("Botão {button}: MUDOU"), &news);
        }
    }

    println!("\nFim: {found} de {BUTTONS} botões mudaram alguma resposta. Copie tudo e me mande.");
    Ok(())
}

fn prompt(text: &str) -> Result<()> {
    println!("{text}");
    io::stdout().flush()?;
    let read = io::stdin().read_line(&mut String::new())?;
    ensure!(read > 0, "este teste precisa de um terminal");
    Ok(())
}

fn observe(scanner: &Scanner) -> Result<Seen> {
    println!("Observando por {} segundos...", STEP.as_secs());
    let mut seen = Seen::new();
    let start = Instant::now();
    while start.elapsed() < STEP {
        add(&mut seen, scanner.idle_replies()?);
        thread::sleep(POLL);
    }
    Ok(seen)
}

fn add(seen: &mut Seen, replies: Vec<IdleReply>) {
    seen.extend(replies.into_iter().map(|reply| (reply.query, reply.data)));
}

fn print_seen(title: &str, seen: &Seen) {
    println!("{title}");
    for (query, data) in seen {
        println!("  {query}: {data:02x?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_new_replies_count_as_a_button() {
        let reply = |query, data: &[u8]| IdleReply {
            query,
            data: data.to_vec(),
        };
        let (mut resting, mut pressed) = (Seen::new(), Seen::new());
        add(
            &mut resting,
            vec![reply("1b 03", &[0x18, 0]), reply("1e 65", &[0])],
        );
        add(
            &mut pressed,
            vec![reply("1b 03", &[0x18, 0]), reply("1e 65", &[1])],
        );
        add(
            &mut pressed,
            vec![reply("1b 03", &[0x18, 0]), reply("1e 65", &[0])],
        );
        assert_eq!(&pressed - &resting, Seen::from([("1e 65", vec![1])]));
    }
}
