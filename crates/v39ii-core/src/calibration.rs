use tracing::debug;

use crate::Error;
use crate::plan::TRAILER;
use crate::recipe::Slot;

/// Faixa aceita para o nível de luz. As gravações ficaram entre 37.000 e 38.600;
/// longe disso, algo não é o que o driver supõe.
const PLAUSIBLE_LIGHT: std::ops::RangeInclusive<f64> = 20_000.0..=56_000.0;

/// Correção de luz do sensor.
///
/// Cada pixel tem um "zero" próprio, medido com a luz apagada, e uma
/// sensibilidade própria, medida sobre a faixa branca interna. A conta foi
/// deduzida das leituras e está explicada em `docs/protocolo.md`.
pub struct Calibration {
    /// Pixels crus por linha e por cor.
    width: usize,
    planes: usize,
    /// Leituras cruas, em u16, com os planos de cor em sequência.
    dark: Vec<u8>,
    white: Vec<u8>,
    levels: [u16; 5],
    table: Vec<u8>,
    /// Ganho contado de 128 em 128, e não de 64 em 64.
    coarse: bool,
}

impl Calibration {
    pub fn new(width: usize, planes: usize) -> Self {
        Self {
            width,
            planes,
            dark: Vec::new(),
            white: Vec::new(),
            levels: [0; 5],
            table: Vec::new(),
            coarse: false,
        }
    }

    /// A unidade de ganho da tabela, que o scanner precisa saber.
    pub fn coarse(&self) -> bool {
        self.coarse
    }

    pub fn add_dark(&mut self, block: &[u8]) {
        self.dark
            .extend(&block[..block.len().saturating_sub(TRAILER)]);
    }

    pub fn add_white(&mut self, block: &[u8]) {
        self.white
            .extend(&block[..block.len().saturating_sub(TRAILER)]);
    }

    /// Calcula o que o roteiro pede agora. `None` para valores da área.
    pub fn fill(&mut self, slot: Slot) -> Result<Option<Vec<u8>>, Error> {
        match slot {
            Slot::Levels => {
                if self.table.is_empty() {
                    let blacks = blacks(&self.dark_line()?);
                    self.levels[3..].copy_from_slice(&blacks.map(to_u16));
                }
                let [lights @ .., even, odd] = self.levels;
                let blacks = [even, odd].repeat(3);
                Ok(Some(
                    lights
                        .into_iter()
                        .chain(blacks)
                        .flat_map(u16::to_le_bytes)
                        .collect(),
                ))
            }
            Slot::Table => {
                self.compute_table()?;
                Ok(Some(self.table.clone()))
            }
            _ => Ok(None),
        }
    }

    /// Escuro de cada pixel, igual para todas as cores.
    fn dark_line(&self) -> Result<Vec<f64>, Error> {
        let lines = self.lines(&self.dark, 1);
        if lines.is_empty() {
            return Err(Error::Calibration("faltou a leitura escura"));
        }
        Ok((0..self.width).map(|x| mean(&column(&lines, x))).collect())
    }

    /// Separa a leitura em linhas de `planes` cores.
    fn lines<'a>(&self, data: &'a [u8], planes: usize) -> Vec<&'a [u8]> {
        data.chunks_exact(self.width * planes * 2).collect()
    }

    fn compute_table(&mut self) -> Result<(), Error> {
        let dark = self.dark_line()?;
        let blacks = blacks(&dark);
        let lines = self.lines(&self.white, self.planes);
        if lines.is_empty() {
            return Err(Error::Calibration("faltou a leitura branca"));
        }
        let mut planes = Vec::new();
        for plane in 0..self.planes {
            let light: Vec<f64> = (0..self.width)
                .map(|x| brighter_half(column(&lines, plane * self.width + x)) - dark[x])
                .collect();
            let reference = lowest(light.iter());
            debug!(plane, reference, "nível de luz");
            if !PLAUSIBLE_LIGHT.contains(&reference) {
                return Err(Error::Calibration("a luz do sensor está fora do esperado"));
            }
            self.levels[plane] = to_u16(reference);
            planes.push((light, reference));
        }
        // O ganho tem 8 bits. Se algum pixel não couber, todos passam à unidade
        // maior, como nas gravações de 1200 e 2400 dpi em cor.
        let highest = planes
            .iter()
            .flat_map(|(light, reference)| light.iter().map(move |value| value - reference))
            .fold(0.0, f64::max);
        self.coarse = highest >= 256.0 * 64.0;
        let unit = if self.coarse { 128.0 } else { 64.0 };
        let mut table = Vec::with_capacity(self.width * self.planes * 2);
        let mut clipped = 0;
        for (light, reference) in &planes {
            for x in 0..self.width {
                let gain = (light[x] - reference) / unit;
                let zero = (dark[x] - blacks[x % 2]) / 16.0;
                clipped += usize::from(gain >= 256.0 || zero >= 256.0);
                // Em `as u8`, o que passa de 255 fica em 255.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                table.extend([zero as u8, gain as u8]);
            }
        }
        if self.planes == 1 {
            self.levels[1] = self.levels[0];
            self.levels[2] = self.levels[0];
        }
        debug!(
            clipped,
            coarse = self.coarse,
            "pixels fora da faixa da correção"
        );
        self.table = table;
        Ok(())
    }
}

/// O pixel mais escuro de cada metade do sensor.
fn blacks(dark: &[f64]) -> [f64; 2] {
    [0, 1].map(|half| lowest(dark.iter().skip(half).step_by(2)))
}

/// Os valores de um pixel em todas as linhas.
fn column(lines: &[&[u8]], x: usize) -> Vec<u16> {
    lines
        .iter()
        .map(|line| u16::from_le_bytes([line[2 * x], line[2 * x + 1]]))
        .collect()
}

#[allow(clippy::cast_precision_loss)]
fn mean(values: &[u16]) -> f64 {
    values.iter().map(|&v| f64::from(v)).sum::<f64>() / values.len() as f64
}

/// Média da metade mais clara: poeira na faixa branca só escurece.
fn brighter_half(mut values: Vec<u16>) -> f64 {
    values.sort_unstable();
    mean(&values[values.len() / 2..])
}

fn lowest<'a>(values: impl Iterator<Item = &'a f64>) -> f64 {
    values.copied().fold(f64::INFINITY, f64::min)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn to_u16(value: f64) -> u16 {
    value as u16
}
