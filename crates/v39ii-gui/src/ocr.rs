//! Texto da página, lido pelo Tesseract instalado no sistema.

use std::io;
use std::path::Path;
use std::process::Command;

/// Como instalar o que falta.
pub const INSTALL: &str = "sudo apt install tesseract-ocr tesseract-ocr-por";

/// Uma palavra e onde ela está, em pixels.
#[derive(Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl Word {
    /// A mesma palavra em uma imagem `scale` vezes maior.
    pub fn scaled(self, scale: f32) -> Self {
        Self {
            text: self.text,
            left: self.left * scale,
            top: self.top * scale,
            width: self.width * scale,
            height: self.height * scale,
        }
    }
}

/// Diz se o Tesseract e o português estão instalados.
pub fn is_available() -> bool {
    Command::new("tesseract")
        .arg("--list-langs")
        .output()
        .is_ok_and(|output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .any(|line| line.trim() == "por")
        })
}

pub fn read(image: &Path, dpi: u16) -> io::Result<Vec<Word>> {
    let output = Command::new("tesseract")
        .arg(image)
        .args(["stdout", "-l", "por", "--dpi", &dpi.to_string(), "tsv"])
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "o Tesseract falhou: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(parse(&String::from_utf8_lossy(&output.stdout)))
}

/// Colunas do TSV: nível, página, bloco, parágrafo, linha, palavra, esquerda,
/// topo, largura, altura, confiança e texto. O nível 5 é o das palavras.
fn parse(table: &str) -> Vec<Word> {
    table
        .lines()
        .filter_map(|line| {
            let columns: Vec<_> = line.split('\t').collect();
            let [level, _, _, _, _, _, left, top, width, height, _, text] = columns[..] else {
                return None;
            };
            if level != "5" || text.trim().is_empty() {
                return None;
            }
            Some(Word {
                text: text.trim().to_owned(),
                left: left.parse().ok()?,
                top: top.parse().ok()?,
                width: width.parse().ok()?,
                height: height.parse().ok()?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_the_words() {
        let table = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
                     4\t1\t1\t1\t1\t0\t10\t20\t300\t40\t-1\t\n\
                     5\t1\t1\t1\t1\t1\t10\t20\t90\t40\t96.1\tInstalação\n\
                     5\t1\t1\t1\t1\t2\t110\t20\t9\t40\t30.0\t \n";
        let words = parse(table);
        assert_eq!(words.len(), 1);
        assert_eq!(words[0].text, "Instalação");
        assert!((words[0].width - 90.0).abs() < f32::EPSILON);
    }
}
