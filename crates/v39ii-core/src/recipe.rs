//! Lê um roteiro gravado e o transforma em passos.
//!
//! Os arquivos em `recipes/` são gravações do Epson Scan 2 em texto, um comando
//! por linha. O driver repete esses comandos e só calcula os valores marcados com
//! `{nome}`: a área pedida e a correção de luz.

use crate::{ColorMode, Error};

const GRAY_300: &str = include_str!("../recipes/cinza300.txt");
const COLOR_300: &str = include_str!("../recipes/cor300.txt");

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
    /// Valor que o driver calcula.
    Fill(Slot),
    /// Resposta que precisa ser igual à gravada.
    Expect(Vec<u8>),
    /// Medida ou dado do aparelho, marcado com `<~` no roteiro. O valor gravado
    /// serve de comparação; só o tamanho é conferido.
    Measure(Vec<u8>),
    /// Leitura do sensor ou da memória, com o tamanho.
    Data(Role, usize),
    /// Todos os blocos da imagem.
    Image,
}

/// Valores calculados pelo driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// Resumo da área.
    Register,
    /// Níveis de luz e de preto.
    Levels,
    /// Correção de cada pixel.
    Table,
    /// Passos do motor até o topo da área.
    MoveToTop,
    /// Passos do motor durante a imagem.
    Advance,
    /// Janela de leitura da imagem.
    Window,
}

/// Para que serve uma leitura.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Dark,
    White,
    Other,
}

/// Roteiro de 300 dpi do modo pedido.
pub fn load(mode: ColorMode) -> Result<Vec<Step>, Error> {
    parse(match mode {
        ColorMode::Gray => GRAY_300,
        ColorMode::Color => COLOR_300,
    })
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
    let parts = columns.map(parse_part).collect::<Option<Vec<_>>>()?;
    if parts.is_empty() {
        return None;
    }
    Some(Step::Command(Command {
        line,
        opcode,
        parts,
    }))
}

fn parse_part(text: &str) -> Option<Part> {
    let (direction, content) = text.split_once(' ')?;
    match (direction, content) {
        (">", "(256 B, identidade 00..ff)") => return Some(Part::Send((0..=255).collect())),
        (">", "{registro}") => return Some(Part::Fill(Slot::Register)),
        (">", "{niveis}") => return Some(Part::Fill(Slot::Levels)),
        (">", "{tabela}") => return Some(Part::Fill(Slot::Table)),
        (">", "{posicao}") => return Some(Part::Fill(Slot::MoveToTop)),
        (">", "{avanco}") => return Some(Part::Fill(Slot::Advance)),
        (">", "{janela}") => return Some(Part::Fill(Slot::Window)),
        ("<", "{imagem}") => return Some(Part::Image),
        _ => {}
    }
    if direction == "<"
        && let Some((role, size)) = content.split_once('(')
    {
        let role = match role.trim() {
            "escuro" => Role::Dark,
            "branco" => Role::White,
            "" => Role::Other,
            _ => return None,
        };
        return Some(Part::Data(role, size.split_once(" B")?.0.parse().ok()?));
    }
    let bytes = hex(content)?;
    match direction {
        ">" => Some(Part::Send(bytes)),
        "<" => Some(Part::Expect(bytes)),
        "<~" => Some(Part::Measure(bytes)),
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
        for text in ["> (3 B, não sei)", "> {outro}", "< claro (8 B !)", "? 06"] {
            let result = parse(&format!("# título\n   1.0  1e 41  {text}  < 06\n"));
            assert!(matches!(result, Err(Error::Recipe { line: 2 })), "{text}");
        }
    }
}
