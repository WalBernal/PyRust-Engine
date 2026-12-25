//! Resaltado de sintaxis de Python (sencillo y rápido, sin dependencias).

use std::ops::Range;

/// Tipo de cada trozo del código.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Texto normal (nombres, operadores, espacios).
    Plain,
    /// Palabra reservada (`def`, `if`, `return`...).
    Keyword,
    /// `True`, `False`, `None`, `self`.
    Constant,
    /// Función o tipo de Python (`print`, `len`, `range`...).
    Builtin,
    /// Parte de la API del motor (`Input`, `Scene`, `Vec2`...).
    Motor,
    /// Nombre que se está definiendo (`def nombre`, `class Nombre`).
    Definition,
    /// Número.
    Number,
    /// Texto entre comillas.
    String,
    /// Comentario.
    Comment,
    /// Decorador (`@property`).
    Decorator,
}

/// Palabras reservadas de Python.
pub const KEYWORDS: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif",
    "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda",
    "match", "case", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with",
    "yield",
];
const CONSTANTS: &[&str] = &["True", "False", "None", "self"];
/// Funciones y tipos de Python.
pub const BUILTINS: &[&str] = &[
    "abs",
    "all",
    "any",
    "bool",
    "dict",
    "enumerate",
    "filter",
    "float",
    "int",
    "isinstance",
    "len",
    "list",
    "map",
    "max",
    "min",
    "print",
    "range",
    "reversed",
    "round",
    "set",
    "sorted",
    "str",
    "sum",
    "super",
    "tuple",
    "type",
    "zip",
    "random",
    "math",
];
/// Nombres del módulo `motor` (se resaltan para que el alumno vea qué viene del motor).
pub const MOTOR: &[&str] = &[
    "Script", "Vec2", "Entity", "Input", "Key", "Mouse", "Draw", "Camera", "Scene", "Time",
    "Audio", "Game", "UI", "Save", "motor",
];

/// Divide `text` en trozos con su tipo. Los trozos cubren todo el texto, en orden.
pub fn tokenize(text: &str) -> Vec<(Range<usize>, Kind)> {
    let mut out: Vec<(Range<usize>, Kind)> = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    let mut plain_start = 0;
    // ¿La palabra anterior fue `def` o `class`?
    let mut defining = false;

    let push =
        |out: &mut Vec<(Range<usize>, Kind)>, plain_start: &mut usize, r: Range<usize>, k: Kind| {
            if *plain_start < r.start {
                out.push((*plain_start..r.start, Kind::Plain));
            }
            *plain_start = r.end;
            out.push((r, k));
        };

    while i < bytes.len() {
        let c = bytes[i];
        match c {
            b'#' => {
                let end = text[i..].find('\n').map_or(text.len(), |n| i + n);
                push(&mut out, &mut plain_start, i..end, Kind::Comment);
                i = end;
            }
            b'"' | b'\'' => {
                let end = string_end(text, i);
                push(&mut out, &mut plain_start, i..end, Kind::String);
                i = end;
            }
            b'@' if line_start(text, i) => {
                let end = word_end(bytes, i + 1);
                push(&mut out, &mut plain_start, i..end, Kind::Decorator);
                i = end;
            }
            b'0'..=b'9' => {
                let mut end = i;
                while end < bytes.len()
                    && (bytes[end].is_ascii_alphanumeric()
                        || bytes[end] == b'.'
                        || bytes[end] == b'_')
                {
                    end += 1;
                }
                push(&mut out, &mut plain_start, i..end, Kind::Number);
                i = end;
            }
            c if c == b'_' || c.is_ascii_alphabetic() || c >= 0x80 => {
                let end = word_end(bytes, i);
                let word = &text[i..end];
                // Prefijos de cadena: f"...", r'...', rb"..."
                if end < bytes.len()
                    && (bytes[end] == b'"' || bytes[end] == b'\'')
                    && word.len() <= 2
                    && word.chars().all(|c| "rRbBfFuU".contains(c))
                {
                    let s_end = string_end(text, end);
                    push(&mut out, &mut plain_start, i..s_end, Kind::String);
                    i = s_end;
                    continue;
                }
                let kind = if defining {
                    Kind::Definition
                } else if KEYWORDS.contains(&word) {
                    Kind::Keyword
                } else if CONSTANTS.contains(&word) {
                    Kind::Constant
                } else if MOTOR.contains(&word) {
                    Kind::Motor
                } else if BUILTINS.contains(&word) {
                    Kind::Builtin
                } else {
                    Kind::Plain
                };
                defining = word == "def" || word == "class";
                if kind != Kind::Plain {
                    push(&mut out, &mut plain_start, i..end, kind);
                }
                i = end;
            }
            _ => {
                if !c.is_ascii_whitespace() {
                    defining = false;
                }
                i += 1;
            }
        }
    }
    if plain_start < text.len() {
        out.push((plain_start..text.len(), Kind::Plain));
    }
    out
}

fn word_end(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len()
        && (bytes[i] == b'_' || bytes[i].is_ascii_alphanumeric() || bytes[i] >= 0x80)
    {
        i += 1;
    }
    i
}

/// ¿Solo hay espacios entre el comienzo de la línea e `i`?
fn line_start(text: &str, i: usize) -> bool {
    text[..i]
        .rsplit('\n')
        .next()
        .is_some_and(|before| before.trim().is_empty())
}

/// Final de la cadena que empieza en `start` (comillas simples, dobles o triples).
fn string_end(text: &str, start: usize) -> usize {
    let bytes = text.as_bytes();
    let quote = bytes[start];
    let triple = bytes.get(start..start + 3) == Some(&[quote; 3]);
    let mut i = start + if triple { 3 } else { 1 };
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'\n' if !triple => return i,
            q if q == quote => {
                if !triple {
                    return i + 1;
                }
                if bytes.get(i..i + 3) == Some(&[quote; 3]) {
                    return i + 3;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    bytes.len()
}

/// Indentación automática: si se acaba de escribir un salto de línea en
/// `cursor - 1`, copia la sangría de la línea anterior (y añade 4 espacios si
/// esa línea termina en `:`). También cambia los tabuladores por 4 espacios.
///
/// `cursor` es un índice de carácter (no de byte). Devuelve el texto y el cursor nuevos.
pub fn auto_indent(old: &str, new: &str, cursor: usize) -> Option<(String, usize)> {
    let mut text = new.to_owned();
    let mut cursor = cursor;
    let mut changed = false;

    if text.contains('\t') {
        let tabs_before = text.chars().take(cursor).filter(|&c| c == '\t').count();
        text = text.replace('\t', "    ");
        cursor += tabs_before * 3;
        changed = true;
    }

    let inserted_newline = new.chars().count() == old.chars().count() + 1
        && cursor > 0
        && text.chars().nth(cursor - 1) == Some('\n');
    if inserted_newline {
        let byte = char_to_byte(&text, cursor - 1);
        let prev_line = text[..byte].rsplit('\n').next().unwrap_or("");
        let mut indent = prev_line.len() - prev_line.trim_start_matches(' ').len();
        let trimmed = prev_line.split('#').next().unwrap_or("").trim_end();
        if trimmed.ends_with(':') {
            indent += 4;
        } else if matches!(
            trimmed.split_whitespace().next(),
            Some("return" | "pass" | "break" | "continue" | "raise")
        ) {
            indent = indent.saturating_sub(4);
        }
        if indent > 0 {
            let at = char_to_byte(&text, cursor);
            text.insert_str(at, &" ".repeat(indent));
            cursor += indent;
            changed = true;
        }
    }
    changed.then_some((text, cursor))
}

/// Resaltado de JSON: claves (como definiciones), textos, números y
/// `true`/`false`/`null`.
pub fn tokenize_json(text: &str) -> Vec<(Range<usize>, Kind)> {
    let mut out: Vec<(Range<usize>, Kind)> = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    let mut plain_start = 0;
    let mut push = |r: Range<usize>, k: Kind, plain_start: &mut usize| {
        if *plain_start < r.start {
            out.push((*plain_start..r.start, Kind::Plain));
        }
        *plain_start = r.end;
        out.push((r, k));
    };
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                let end = string_end(text, i);
                let is_key = text[end..].trim_start().starts_with(':');
                push(
                    i..end,
                    if is_key {
                        Kind::Definition
                    } else {
                        Kind::String
                    },
                    &mut plain_start,
                );
                i = end;
            }
            b'-' | b'0'..=b'9' => {
                let mut end = i + 1;
                while end < bytes.len()
                    && (bytes[end].is_ascii_digit()
                        || matches!(bytes[end], b'.' | b'e' | b'E' | b'+' | b'-'))
                {
                    end += 1;
                }
                push(i..end, Kind::Number, &mut plain_start);
                i = end;
            }
            c if c.is_ascii_alphabetic() => {
                let end = word_end(bytes, i);
                if matches!(&text[i..end], "true" | "false" | "null") {
                    push(i..end, Kind::Constant, &mut plain_start);
                }
                i = end;
            }
            _ => i += 1,
        }
    }
    if plain_start < text.len() {
        out.push((plain_start..text.len(), Kind::Plain));
    }
    out
}

/// Sangría automática para JSON (2 espacios; más después de `{` o `[`).
pub fn auto_indent_json(old: &str, new: &str, cursor: usize) -> Option<(String, usize)> {
    let mut text = new.to_owned();
    let mut cursor = cursor;
    let mut changed = false;
    if text.contains('\t') {
        let tabs_before = text.chars().take(cursor).filter(|&c| c == '\t').count();
        text = text.replace('\t', "  ");
        cursor += tabs_before;
        changed = true;
    }
    let inserted_newline = new.chars().count() == old.chars().count() + 1
        && cursor > 0
        && text.chars().nth(cursor - 1) == Some('\n');
    if inserted_newline {
        let byte = char_to_byte(&text, cursor - 1);
        let prev_line = text[..byte].rsplit('\n').next().unwrap_or("");
        let mut indent = prev_line.len() - prev_line.trim_start_matches(' ').len();
        if prev_line.trim_end().ends_with(['{', '[']) {
            indent += 2;
        }
        if indent > 0 {
            let at = char_to_byte(&text, cursor);
            text.insert_str(at, &" ".repeat(indent));
            cursor += indent;
            changed = true;
        }
    }
    changed.then_some((text, cursor))
}

/// Índice de byte de un índice de carácter.
pub fn char_to_byte(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map_or(text.len(), |(b, _)| b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<(&str, Kind)> {
        tokenize(text)
            .into_iter()
            .filter(|(_, k)| *k != Kind::Plain)
            .map(|(r, k)| (&text[r], k))
            .collect()
    }

    #[test]
    fn tokens_de_python() {
        let code = "from motor import Script, Vec2\n\nclass Heroe(Script):\n    vida = 3  # corazones\n\n    def on_update(self, dt):\n        print(f\"hola {dt}\", 'x', 1.5)\n        return None\n";
        let k = kinds(code);
        use Kind::*;
        assert_eq!(
            k,
            vec![
                ("from", Keyword),
                ("motor", Motor),
                ("import", Keyword),
                ("Script", Motor),
                ("Vec2", Motor),
                ("class", Keyword),
                ("Heroe", Definition),
                ("Script", Motor),
                ("3", Number),
                ("# corazones", Comment),
                ("def", Keyword),
                ("on_update", Definition),
                ("self", Constant),
                ("print", Builtin),
                ("f\"hola {dt}\"", String),
                ("'x'", String),
                ("1.5", Number),
                ("return", Keyword),
                ("None", Constant),
            ]
        );
        // Los trozos cubren todo el texto sin huecos.
        let tokens = tokenize(code);
        let mut pos = 0;
        for (r, _) in &tokens {
            assert_eq!(r.start, pos);
            pos = r.end;
        }
        assert_eq!(pos, code.len());
    }

    #[test]
    fn cadenas_triples_y_sin_cerrar() {
        let code = "x = \"\"\"uno\n\"dos\"\"\"\ny = 'abierta\nz = 1";
        let k = kinds(code);
        assert_eq!(k[0], ("\"\"\"uno\n\"dos\"\"\"", Kind::String));
        assert_eq!(k[1], ("'abierta", Kind::String));
        assert_eq!(k[2], ("1", Kind::Number));
        assert_eq!(
            kinds("@property\ndef a(): pass")[0],
            ("@property", Kind::Decorator)
        );
    }

    #[test]
    fn sangria_automatica() {
        // Enter tras "def f():" → 4 espacios más.
        let old = "    def f():";
        let new = "    def f():\n";
        assert_eq!(
            auto_indent(old, new, 13),
            Some(("    def f():\n        ".to_owned(), 21))
        );
        // Enter tras una línea normal → misma sangría.
        assert_eq!(
            auto_indent("    x = 1", "    x = 1\n", 10),
            Some(("    x = 1\n    ".to_owned(), 14))
        );
        // Enter tras return → una sangría menos.
        assert_eq!(
            auto_indent("        return 1", "        return 1\n", 17),
            Some(("        return 1\n    ".to_owned(), 21))
        );
        // Tabulador → 4 espacios.
        assert_eq!(auto_indent("ab", "a\tb", 2), Some(("a    b".to_owned(), 5)));
        // Escribir una letra no cambia nada.
        assert_eq!(auto_indent("ab", "abc", 3), None);
        // Acentos: el cursor cuenta caracteres, no bytes.
        assert_eq!(
            auto_indent("  canción:", "  canción:\n", 11),
            Some(("  canción:\n      ".to_owned(), 17))
        );
    }
}
