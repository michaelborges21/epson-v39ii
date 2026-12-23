//! Lê um roteiro gravado e o transforma em passos.
//!
//! O arquivo em `recipes/` é a gravação do Epson Scan 2 em texto, um comando por
//! linha. O driver repete esses comandos, sem criar nenhum.

use crate::Error;

const GRAY_300: &str = include_str!("../recipes/cinza300.txt");
/// Tabela de correção que o Epson Scan 2 calculou para o scanner da gravação.
const GRAY_300_TABLE: &[u8] = include_bytes!("../recipes/cinza300-correcao.dat");

/// Um passo do roteiro.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// Consultar o estado até o scanner dizer que está pronto.
    WaitReady,
    /// Enviar um comando e seguir a troca de mensagens dele.
    Command(Command),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Command {
    /// Linha no arquivo do roteiro, para localizar erros e leituras.
    pub line: usize,
    pub opcode: [u8; 2],
    pub parts: Vec<Part>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Part {
    Send(Vec<u8>),
    /// Resposta que precisa ser igual à gravada.
    Expect(Vec<u8>),
    /// Resposta que muda a cada uso: só o tamanho é conferido.
    ExpectLen(usize),
    /// Dados do sensor ou da memória, a guardar.
    Data(usize),
}

/// Roteiro de 300 dpi em cinza: 15 mm a partir do topo do vidro.
pub fn gray_300() -> Result<Vec<Step>, Error> {
    parse(GRAY_300)
}

fn parse(text: &str) -> Result<Vec<Step>, Error> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.starts_with('#') && !line.trim().is_empty())
        .map(|(index, line)| parse_line(index + 1, line).ok_or(Error::Recipe { line: index + 1 }))
        .collect()
}

fn parse_line(line: usize, text: &str) -> Option<Step> {
    // As colunas são separadas por dois ou mais espaços.
    let mut columns = text.split("  ").map(str::trim).filter(|c| !c.is_empty());
    let first = columns.next()?;
    if first == "1b 03" {
        return Some(Step::WaitReady);
    }
    first.parse::<f64>().ok()?; // horário na gravação
    let opcode = hex(columns.next()?)?.try_into().ok()?;
    let mut parts = columns.map(parse_part).collect::<Option<Vec<_>>>()?;
    if parts.is_empty() {
        return None;
    }
    if reply_varies(opcode, &parts)
        && let Some(part) = parts.last_mut()
        && let Part::Expect(bytes) = part
    {
        *part = Part::ExpectLen(bytes.len());
    }
    Some(Step::Command(Command {
        line,
        opcode,
        parts,
    }))
}

/// Só duas respostas curtas mudaram entre as cinco digitalizações gravadas: o
/// contador e a chave da última calibração.
fn reply_varies(opcode: [u8; 2], parts: &[Part]) -> bool {
    parts.iter().any(|part| match part {
        Part::Send(sent) => {
            (opcode == [0x1E, 0xE4] && sent.starts_with(&[0x05]))
                || (opcode == [0x1E, 0x83] && sent.starts_with(&[0x09]))
        }
        _ => false,
    })
}

fn parse_part(text: &str) -> Option<Part> {
    let (direction, content) = text.split_once(' ')?;
    let summary = content
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'));
    match (direction, summary) {
        (">", None) => hex(content).map(Part::Send),
        ("<", None) => hex(content).map(Part::Expect),
        (">", Some("256 B, identidade 00..ff")) => Some(Part::Send((0..=255).collect())),
        (">", Some("5184 B, tabelas/3-cinza300.bin")) => Some(Part::Send(GRAY_300_TABLE.to_vec())),
        ("<", Some(size)) => size.split_once(" B")?.0.parse().ok().map(Part::Data),
        _ => None,
    }
}

fn hex(text: &str) -> Option<Vec<u8>> {
    text.split(' ')
        .map(|byte| u8::from_str_radix(byte, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_text_is_an_error_with_the_line() {
        let result = parse("# título\n   1.0  1e 41  > (3 B, não sei)  < 06\n");
        assert!(matches!(result, Err(Error::Recipe { line: 2 })));
    }
}
