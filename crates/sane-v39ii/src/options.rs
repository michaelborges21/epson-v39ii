//! As opções que os programas mostram: origem, modo, resolução e área.

use std::ffi::{CStr, c_char};
use std::ptr;

use v39ii_core::{ColorMode, MAX_HEIGHT_MM, MAX_WIDTH_MM, RESOLUTIONS, ScanSettings};

use crate::sys::*;

// Posição de cada opção em `DESCRIPTORS`. O SANE exige o total na posição 0;
// as posições 1 e 5 são os títulos dos grupos.
const COUNT: SANE_Int = 0;
const SOURCE: SANE_Int = 2;
const MODE: SANE_Int = 3;
const RESOLUTION: SANE_Int = 4;
const TOP_LEFT_X: SANE_Int = 6;
const TOP_LEFT_Y: SANE_Int = 7;
const BOTTOM_RIGHT_X: SANE_Int = 8;
const BOTTOM_RIGHT_Y: SANE_Int = 9;
const TOTAL: usize = 10;

const FLATBED: &CStr = c"Flatbed";
const COLOR: &CStr = c"Color";
const GRAY: &CStr = c"Gray";
/// Bytes do maior texto aceito, com o nulo final.
const STRING_SIZE: usize = FLATBED.to_bytes_with_nul().len();

const WORD_SIZE: SANE_Int = size_of::<SANE_Word>() as SANE_Int;
const SETTABLE: SANE_Int = SANE_CAP_SOFT_SELECT | SANE_CAP_SOFT_DETECT;

/// Dados estáticos com ponteiros para outros dados estáticos.
struct Shared<T>(T);
// SAFETY: só é usado em `static` imutável cujos ponteiros são `'static`.
unsafe impl<T> Sync for Shared<T> {}

static SOURCES: Shared<[*const c_char; 2]> = Shared([FLATBED.as_ptr(), ptr::null()]);
static MODES: Shared<[*const c_char; 3]> = Shared([COLOR.as_ptr(), GRAY.as_ptr(), ptr::null()]);
static RESOLUTION_LIST: [SANE_Word; RESOLUTIONS.len() + 1] = resolution_list();
static X_RANGE: SANE_Range = millimeters_up_to(MAX_WIDTH_MM);
static Y_RANGE: SANE_Range = millimeters_up_to(MAX_HEIGHT_MM);

static DESCRIPTORS: Shared<[SANE_Option_Descriptor; TOTAL]> = Shared([
    SANE_Option_Descriptor {
        cap: SANE_CAP_SOFT_DETECT,
        ..option(
            c"",
            c"Number of options",
            c"Read-only option that specifies how many options a specific device supports.",
            SANE_TYPE_INT,
        )
    },
    group(c"standard", c"Scan mode"),
    string_option(
        c"source",
        c"Scan source",
        c"Selects the scan source.",
        &SOURCES.0,
    ),
    string_option(c"mode", c"Scan mode", c"Selects the scan mode.", &MODES.0),
    SANE_Option_Descriptor {
        unit: SANE_UNIT_DPI,
        constraint_type: SANE_CONSTRAINT_WORD_LIST,
        constraint: SANE_Option_Descriptor__bindgen_ty_1 {
            word_list: RESOLUTION_LIST.as_ptr(),
        },
        ..option(
            c"resolution",
            c"Scan resolution",
            c"Sets the resolution of the scanned image.",
            SANE_TYPE_INT,
        )
    },
    group(c"geometry", c"Geometry"),
    length_option(
        c"tl-x",
        c"Top-left x",
        c"Top-left x position of scan area.",
        &X_RANGE,
    ),
    length_option(
        c"tl-y",
        c"Top-left y",
        c"Top-left y position of scan area.",
        &Y_RANGE,
    ),
    length_option(
        c"br-x",
        c"Bottom-right x",
        c"Bottom-right x position of scan area.",
        &X_RANGE,
    ),
    length_option(
        c"br-y",
        c"Bottom-right y",
        c"Bottom-right y position of scan area.",
        &Y_RANGE,
    ),
]);

const fn option(
    name: &'static CStr,
    title: &'static CStr,
    description: &'static CStr,
    kind: SANE_Value_Type,
) -> SANE_Option_Descriptor {
    SANE_Option_Descriptor {
        name: name.as_ptr(),
        title: title.as_ptr(),
        desc: description.as_ptr(),
        type_: kind,
        unit: SANE_UNIT_NONE,
        size: WORD_SIZE,
        cap: SETTABLE,
        constraint_type: SANE_CONSTRAINT_NONE,
        constraint: SANE_Option_Descriptor__bindgen_ty_1 { range: ptr::null() },
    }
}

const fn group(name: &'static CStr, title: &'static CStr) -> SANE_Option_Descriptor {
    SANE_Option_Descriptor {
        size: 0,
        cap: 0,
        ..option(name, title, c"", SANE_TYPE_GROUP)
    }
}

/// `values` precisa terminar em um ponteiro nulo.
const fn string_option(
    name: &'static CStr,
    title: &'static CStr,
    description: &'static CStr,
    values: &'static [*const c_char],
) -> SANE_Option_Descriptor {
    SANE_Option_Descriptor {
        size: STRING_SIZE as SANE_Int,
        constraint_type: SANE_CONSTRAINT_STRING_LIST,
        constraint: SANE_Option_Descriptor__bindgen_ty_1 {
            string_list: values.as_ptr(),
        },
        ..option(name, title, description, SANE_TYPE_STRING)
    }
}

const fn length_option(
    name: &'static CStr,
    title: &'static CStr,
    description: &'static CStr,
    range: &'static SANE_Range,
) -> SANE_Option_Descriptor {
    SANE_Option_Descriptor {
        unit: SANE_UNIT_MM,
        constraint_type: SANE_CONSTRAINT_RANGE,
        constraint: SANE_Option_Descriptor__bindgen_ty_1 { range },
        ..option(name, title, description, SANE_TYPE_FIXED)
    }
}

/// O SANE espera o tamanho da lista no primeiro elemento.
const fn resolution_list() -> [SANE_Word; RESOLUTIONS.len() + 1] {
    let mut list = [0; RESOLUTIONS.len() + 1];
    list[0] = RESOLUTIONS.len() as SANE_Word;
    let mut i = 0;
    while i < RESOLUTIONS.len() {
        list[i + 1] = RESOLUTIONS[i] as SANE_Word;
        i += 1;
    }
    list
}

const fn millimeters_up_to(max: f64) -> SANE_Range {
    SANE_Range {
        min: 0,
        max: to_fixed(max),
        quant: 0,
    }
}

/// Número de ponto fixo do SANE: 16 bits inteiros e 16 de fração.
const fn to_fixed(value: f64) -> SANE_Fixed {
    (value * (1 << SANE_FIXED_SCALE_SHIFT) as f64) as SANE_Fixed
}

fn from_fixed(value: SANE_Fixed) -> f64 {
    f64::from(value) / f64::from(1 << SANE_FIXED_SCALE_SHIFT)
}

/// Descritor de uma opção, ou `None` fora da faixa.
pub fn descriptor(index: SANE_Int) -> Option<&'static SANE_Option_Descriptor> {
    DESCRIPTORS.0.get(usize::try_from(index).ok()?)
}

/// Valor de uma opção.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Word(SANE_Word),
    Text(&'static CStr),
}

/// Lê uma opção. `None` para grupos e índices inexistentes.
pub fn get(settings: &ScanSettings, index: SANE_Int) -> Option<Value> {
    Some(match index {
        COUNT => Value::Word(TOTAL as SANE_Word),
        SOURCE => Value::Text(FLATBED),
        MODE => Value::Text(match settings.mode {
            ColorMode::Color => COLOR,
            ColorMode::Gray => GRAY,
        }),
        RESOLUTION => Value::Word(settings.dpi.into()),
        TOP_LEFT_X => Value::Word(to_fixed(settings.area.left)),
        TOP_LEFT_Y => Value::Word(to_fixed(settings.area.top)),
        BOTTOM_RIGHT_X => Value::Word(to_fixed(settings.area.right)),
        BOTTOM_RIGHT_Y => Value::Word(to_fixed(settings.area.bottom)),
        _ => return None,
    })
}

/// Muda uma opção de texto. `None` se o valor ou a opção não servirem.
pub fn set_text(settings: &mut ScanSettings, index: SANE_Int, text: &[u8]) -> Option<SANE_Int> {
    let is = |value: &CStr| text.eq_ignore_ascii_case(value.to_bytes());
    match index {
        SOURCE if is(FLATBED) => Some(0),
        MODE if is(COLOR) => {
            settings.mode = ColorMode::Color;
            Some(SANE_INFO_RELOAD_PARAMS)
        }
        MODE if is(GRAY) => {
            settings.mode = ColorMode::Gray;
            Some(SANE_INFO_RELOAD_PARAMS)
        }
        _ => None,
    }
}

/// Muda uma opção numérica para o valor aceito mais próximo.
///
/// Devolve os avisos do SANE, com `INEXACT` se o valor precisou de ajuste, ou
/// `None` se a opção não for numérica.
pub fn set_word(
    settings: &mut ScanSettings,
    index: SANE_Int,
    requested: SANE_Word,
) -> Option<SANE_Int> {
    let accepted = match index {
        RESOLUTION => {
            settings.dpi = *RESOLUTIONS
                .iter()
                .min_by_key(|&&dpi| SANE_Word::from(dpi).abs_diff(requested))?;
            settings.dpi.into()
        }
        TOP_LEFT_X | TOP_LEFT_Y | BOTTOM_RIGHT_X | BOTTOM_RIGHT_Y => {
            let area = &mut settings.area;
            let (edge, range) = match index {
                TOP_LEFT_X => (&mut area.left, &X_RANGE),
                TOP_LEFT_Y => (&mut area.top, &Y_RANGE),
                BOTTOM_RIGHT_X => (&mut area.right, &X_RANGE),
                _ => (&mut area.bottom, &Y_RANGE),
            };
            let accepted = requested.clamp(range.min, range.max);
            *edge = from_fixed(accepted);
            accepted
        }
        _ => return None,
    };
    let inexact = if accepted == requested {
        0
    } else {
        SANE_INFO_INEXACT
    };
    Some(SANE_INFO_RELOAD_PARAMS | inexact)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(index: SANE_Int) -> &'static CStr {
        let descriptor = descriptor(index).expect("índice válido");
        // SAFETY: todos os nomes são literais terminados em nulo.
        unsafe { CStr::from_ptr(descriptor.name) }
    }

    #[test]
    fn each_index_matches_its_descriptor() {
        for (index, expected) in [
            (COUNT, c""),
            (1, c"standard"),
            (SOURCE, c"source"),
            (MODE, c"mode"),
            (RESOLUTION, c"resolution"),
            (5, c"geometry"),
            (TOP_LEFT_X, c"tl-x"),
            (TOP_LEFT_Y, c"tl-y"),
            (BOTTOM_RIGHT_X, c"br-x"),
            (BOTTOM_RIGHT_Y, c"br-y"),
        ] {
            assert_eq!(name(index), expected);
        }
        assert!(descriptor(-1).is_none());
        assert!(descriptor(TOTAL as SANE_Int).is_none());
    }

    #[test]
    fn numbers_move_to_the_nearest_accepted_value() {
        let mut settings = ScanSettings::default();
        let adjusted = Some(SANE_INFO_RELOAD_PARAMS | SANE_INFO_INEXACT);

        assert_eq!(set_word(&mut settings, RESOLUTION, 290), adjusted);
        assert_eq!(settings.dpi, 300);
        assert_eq!(
            set_word(&mut settings, RESOLUTION, SANE_Word::MIN),
            adjusted
        );
        assert_eq!(settings.dpi, 75);
        assert_eq!(
            set_word(&mut settings, RESOLUTION, 600),
            Some(SANE_INFO_RELOAD_PARAMS)
        );

        assert_eq!(
            set_word(&mut settings, BOTTOM_RIGHT_X, SANE_Word::MAX),
            adjusted
        );
        assert_eq!(
            get(&settings, BOTTOM_RIGHT_X),
            Some(Value::Word(X_RANGE.max))
        );
    }

    #[test]
    fn default_area_is_the_whole_glass() {
        let settings = ScanSettings::default();
        assert_eq!(
            get(&settings, BOTTOM_RIGHT_X),
            Some(Value::Word(X_RANGE.max))
        );
        assert_eq!(
            get(&settings, BOTTOM_RIGHT_Y),
            Some(Value::Word(Y_RANGE.max))
        );
    }

    #[test]
    fn refuses_unknown_text_and_read_only_options() {
        let mut settings = ScanSettings::default();
        assert_eq!(set_text(&mut settings, MODE, b"Lineart"), None);
        assert_eq!(set_text(&mut settings, RESOLUTION, b"Gray"), None);
        assert_eq!(set_word(&mut settings, COUNT, 3), None);
        assert_eq!(set_word(&mut settings, MODE, 3), None);
        assert_eq!(settings, ScanSettings::default());
    }
}
