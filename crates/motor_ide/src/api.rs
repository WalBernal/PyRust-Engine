//! La API de `motor` leída de su stub (`motor.pyi`): para el autocompletado,
//! la ayuda en línea y avisar de nombres mal escritos (`Input.vectr`).

use std::collections::BTreeMap;

/// Qué es un miembro (decide el icono y si se añade `()` al completar).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberKind {
    /// Método o función.
    Method,
    /// Propiedad o campo.
    Field,
    /// Clase.
    Class,
    /// Palabra clave o función de Python.
    Python,
    /// Nombre definido en el propio archivo.
    Local,
}

/// Un nombre que se puede escribir después de un punto (o suelto).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// Nombre.
    pub name: String,
    /// Tipo.
    pub kind: MemberKind,
    /// Firma corta: `(key: str) -> bool`.
    pub signature: String,
    /// Primera parte de la documentación.
    pub doc: String,
}

/// La API completa.
#[derive(Debug, Default, Clone)]
pub struct Api {
    /// Miembros de cada clase (`_Input`, `Vec2`, `Entity`...).
    pub classes: BTreeMap<String, Vec<Member>>,
    /// Objetos globales y su clase (`Input` → `_Input`).
    pub globals: BTreeMap<String, String>,
}

impl Api {
    /// Lee el stub.
    pub fn parse(stub: &str) -> Self {
        let mut api = Api::default();
        let lines: Vec<&str> = stub.lines().collect();
        let mut class: Option<String> = None;
        let mut decorators: Vec<&str> = Vec::new();
        let mut i = 0;
        while i < lines.len() {
            let line = lines[i];
            let trimmed = line.trim();
            let indent = line.len() - line.trim_start().len();
            i += 1;
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if indent == 0 {
                decorators.clear();
                if let Some(rest) = trimmed.strip_prefix("class ") {
                    let name: String = rest
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '_')
                        .collect();
                    api.classes.entry(name.clone()).or_default();
                    class = Some(name);
                } else if let Some((name, ty)) = trimmed.split_once(':')
                    && is_ident(name.trim())
                    && !trimmed.contains('=')
                {
                    api.globals
                        .insert(name.trim().to_owned(), ty.trim().to_owned());
                    class = None;
                } else {
                    class = None;
                }
                continue;
            }
            let Some(class_name) = &class else {
                continue;
            };
            if indent != 4 {
                continue;
            }
            if let Some(dec) = trimmed.strip_prefix('@') {
                decorators.push(dec);
                continue;
            }
            let member = if let Some(rest) = trimmed.strip_prefix("def ") {
                // La firma puede ocupar varias líneas hasta el ':' final.
                let mut sig = rest.to_owned();
                while !sig.trim_end().ends_with(':')
                    && !sig.trim_end().ends_with("...")
                    && i < lines.len()
                {
                    sig.push(' ');
                    sig.push_str(lines[i].trim());
                    i += 1;
                }
                let name: String = sig
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                let property = decorators.contains(&"property");
                let overload = decorators.contains(&"overload");
                decorators.clear();
                if name.starts_with("__") || overload {
                    skip_doc(&lines, &mut i, 8);
                    continue;
                }
                let doc = read_doc(&lines, &mut i, 8);
                let signature = short_signature(&sig[name.len()..]);
                Member {
                    name,
                    kind: if property {
                        MemberKind::Field
                    } else {
                        MemberKind::Method
                    },
                    signature: if property {
                        signature
                            .split_once("->")
                            .map(|(_, ty)| format!(": {}", ty.trim()))
                            .unwrap_or_default()
                    } else {
                        signature
                    },
                    doc,
                }
            } else if let Some((name, ty)) = trimmed.split_once(':')
                && is_ident(name.trim())
            {
                decorators.clear();
                let doc = read_doc(&lines, &mut i, 4);
                Member {
                    name: name.trim().to_owned(),
                    kind: MemberKind::Field,
                    signature: format!(": {}", ty.trim()),
                    doc,
                }
            } else {
                decorators.clear();
                continue;
            };
            api.classes
                .entry(class_name.clone())
                .or_default()
                .push(member);
        }
        api
    }

    /// Miembros de lo que hay antes del punto (`Input`, `Vec2`, `self`...).
    pub fn members_of(&self, object: &str) -> Option<&[Member]> {
        let class = match object {
            "self" => "Script",
            "entity" | "self.entity" => "Entity",
            other => self.globals.get(other).map_or(other, String::as_str),
        };
        if class.starts_with('_') && !self.globals.values().any(|c| c == class) {
            return None;
        }
        self.classes.get(class).map(Vec::as_slice)
    }

    /// Nombres de primer nivel de `motor` (clases públicas y objetos globales).
    pub fn top_level(&self) -> Vec<Member> {
        let mut out: Vec<Member> = self
            .classes
            .keys()
            .filter(|c| !c.starts_with('_'))
            .map(|c| Member {
                name: c.clone(),
                kind: MemberKind::Class,
                signature: String::new(),
                doc: String::new(),
            })
            .collect();
        out.extend(self.globals.keys().map(|g| Member {
            name: g.clone(),
            kind: MemberKind::Field,
            signature: String::new(),
            doc: String::new(),
        }));
        out
    }

    /// Busca usos de `Global.nombre` que no existen en la API (`Input.vectr`).
    ///
    /// Devuelve `(línea, columna, mensaje)` (desde 1). Solo mira los objetos
    /// globales y las clases de `motor`, y no cuenta comentarios ni textos.
    pub fn unknown_members(&self, text: &str) -> Vec<(usize, usize, String)> {
        let mut out = Vec::new();
        let tokens = crate::highlight::tokenize(text);
        for (range, kind) in &tokens {
            if *kind != crate::highlight::Kind::Motor {
                continue;
            }
            let object = &text[range.clone()];
            let after = &text[range.end..];
            let Some(rest) = after.strip_prefix('.') else {
                continue;
            };
            let attr: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if attr.is_empty() {
                continue;
            }
            let Some(members) = self.members_of(object) else {
                continue;
            };
            if members.iter().any(|m| m.name == attr) {
                continue;
            }
            let before = &text[..range.start];
            let line = before.matches('\n').count() + 1;
            let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count())
                + object.chars().count()
                + 2;
            let suggestion = closest(&attr, members.iter().map(|m| m.name.as_str()));
            let message = match suggestion {
                Some(s) => format!("{object} no tiene '{attr}'. ¿Quisiste decir '{s}'?"),
                None => format!("{object} no tiene '{attr}'"),
            };
            out.push((line, column, message));
        }
        out
    }
}

fn is_ident(s: &str) -> bool {
    !s.is_empty()
        && s.chars().all(|c| c.is_alphanumeric() || c == '_')
        && !s.starts_with(|c: char| c.is_ascii_digit())
}

/// `(self, key: str) -> bool:` → `(key: str) -> bool`.
fn short_signature(sig: &str) -> String {
    let sig = sig
        .trim()
        .trim_end_matches("...")
        .trim()
        .trim_end_matches(':');
    let sig = sig.split_whitespace().collect::<Vec<_>>().join(" ");
    let sig = sig
        .replace("( ", "(")
        .replace(", )", ")")
        .replace(",)", ")")
        .replace(" )", ")");
    sig.replacen("(self, ", "(", 1).replacen("(self)", "()", 1)
}

/// Lee el docstring que empieza en la línea `i` (con esa sangría).
fn read_doc(lines: &[&str], i: &mut usize, indent: usize) -> String {
    let Some(first) = lines.get(*i) else {
        return String::new();
    };
    let lead = first.len() - first.trim_start().len();
    let t = first.trim();
    if lead < indent || !t.starts_with("\"\"\"") {
        return String::new();
    }
    *i += 1;
    let mut doc = t.trim_start_matches("\"\"\"").to_owned();
    if doc.ends_with("\"\"\"") {
        doc.truncate(doc.len() - 3);
    } else {
        while let Some(l) = lines.get(*i) {
            *i += 1;
            let l = l.trim();
            if let Some(end) = l.strip_suffix("\"\"\"") {
                doc.push(' ');
                doc.push_str(end);
                break;
            }
            doc.push(' ');
            doc.push_str(l);
        }
    }
    doc.replace("``", "").trim().to_owned()
}

fn skip_doc(lines: &[&str], i: &mut usize, indent: usize) {
    let _ = read_doc(lines, i, indent);
}

/// Distancia de edición (para "¿quisiste decir...?").
pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur.push((prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

/// El nombre más parecido (si se parece lo bastante).
pub fn closest<'a>(word: &str, names: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let max = (word.chars().count() / 3).max(1);
    names
        .map(|n| (edit_distance(&word.to_lowercase(), &n.to_lowercase()), n))
        .filter(|(d, _)| *d <= max)
        .min_by_key(|(d, _)| *d)
        .map(|(_, n)| n)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STUB: &str = r#"
class Vec2:
    ZERO: Vec2
    @overload
    def __init__(self, x: float = 0.0) -> None:
        """Doc."""
    @property
    def x(self) -> float: ...
    def length(self) -> float: ...
    def lerp(self, other: VecLike, t: float) -> Vec2:
        """Mezcla: ``t = 0`` → este vector."""

class _Input:
    def key_down(self, key: str) -> bool:
        """¿Está pulsada?"""
    def vector(
        self,
        left: Optional[str] = None,
    ) -> Vec2:
        """Dirección de movimiento."""

class Script:
    position: Vec2
    """Posición."""
    def on_start(self) -> None: ...

Input: _Input
"#;

    #[test]
    fn lee_el_stub() {
        let api = Api::parse(STUB);
        assert_eq!(api.globals.get("Input").map(String::as_str), Some("_Input"));
        let input = api.members_of("Input").unwrap();
        let names: Vec<_> = input.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["key_down", "vector"]);
        assert_eq!(input[0].signature, "(key: str) -> bool");
        assert_eq!(input[0].doc, "¿Está pulsada?");
        assert_eq!(input[1].signature, "(left: Optional[str] = None) -> Vec2");
        let vec2 = api.members_of("Vec2").unwrap();
        let names: Vec<_> = vec2.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["ZERO", "x", "length", "lerp"]);
        assert_eq!(vec2[1].kind, MemberKind::Field);
        assert_eq!(vec2[1].signature, ": float");
        assert_eq!(vec2[3].doc, "Mezcla: t = 0 → este vector.");
        let script = api.members_of("self").unwrap();
        assert_eq!(script[0].doc, "Posición.");
        assert!(api.members_of("_Input").is_some());
        assert!(api.members_of("Nada").is_none());
    }

    #[test]
    fn avisa_de_nombres_que_no_existen() {
        let api = Api::parse(STUB);
        let code = "from motor import Input\n\nd = Input.vectr()  # Input.nada\nx = Input.vector()\ns = \"Input.otro\"\n";
        let issues = api.unknown_members(code);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].0, 3);
        assert_eq!(issues[0].1, 11);
        assert_eq!(
            issues[0].2,
            "Input no tiene 'vectr'. ¿Quisiste decir 'vector'?"
        );
        assert_eq!(
            closest("velocidda", ["velocidad", "vida"].into_iter()),
            Some("velocidad")
        );
        assert_eq!(closest("xyz", ["velocidad"].into_iter()), None);
    }
}
