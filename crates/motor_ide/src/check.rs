//! Revisar el proyecto antes de ejecutarlo (y los scripts mientras se escriben).
//!
//! - **Scripts**: errores de sintaxis (con el Python del motor, sin ejecutar
//!   nada) y nombres de la API mal escritos (`Input.vectr`).
//! - **JSON** (`proyecto.json`, escenas y prefabs): que se pueda leer y que lo
//!   que nombra exista: prefabs, imágenes, sonidos, scripts y sus clases.

use std::path::Path;
use std::sync::Arc;

use serde_json::Value;

use crate::api::{Api, closest};
use crate::project::{ProjectFiles, full};

/// ¿Impide ejecutar el juego?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// El juego fallaría: no se ejecuta.
    Error,
    /// Probablemente está mal, pero se puede ejecutar.
    Warning,
}

/// Una corrección automática de 1 clic para un problema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickFix {
    /// Etiqueta del botón (ej. `"Corregir → vector"`).
    pub label: String,
    /// Texto equivocado en esa línea.
    pub old_text: String,
    /// Texto correcto que lo sustituye.
    pub new_text: String,
}

/// Un problema en un archivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Archivo (relativo al proyecto).
    pub rel: String,
    /// Línea (desde 1).
    pub line: usize,
    /// Columna (desde 1; 0 = toda la línea).
    pub column: usize,
    /// Explicación.
    pub message: String,
    /// Gravedad.
    pub severity: Severity,
    /// Corrección rápida de 1 clic, si se conoce.
    pub fix: Option<QuickFix>,
}

/// Compila un script sin ejecutarlo: `(código, archivo)` →
/// `Ok(None)` si está bien u `Ok(Some((línea, columna, mensaje)))`.
pub type SyntaxChecker =
    Arc<dyn Fn(&str, &str) -> Result<Option<(usize, usize, String)>, String> + Send + Sync>;

/// Revisa un script (lo que hay en el editor, aunque no esté guardado).
pub fn check_script(
    rel: &str,
    text: &str,
    checker: Option<&SyntaxChecker>,
    api: &Api,
    root: &Path,
    files: &ProjectFiles,
) -> Vec<Problem> {
    let mut out = Vec::new();
    if let Some(checker) = checker
        && let Ok(Some((line, column, message))) = checker(text, rel)
    {
        out.push(Problem {
            rel: rel.to_owned(),
            line,
            column,
            message,
            severity: Severity::Error,
            fix: None,
        });
        // Con un error de sintaxis lo demás no es fiable.
        return out;
    }
    for (line, column, message) in api.unknown_members(text) {
        let fix = extract_typo_fix(&message);
        out.push(Problem {
            rel: rel.to_owned(),
            line,
            column,
            message,
            severity: Severity::Error,
            fix,
        });
    }
    out.extend(missing_files_in_strings(rel, text, root, files));
    out.extend(forbidden_imports(rel, text, files));
    out
}

/// Extrae una corrección rápida de mensajes `"X no tiene 'mal'. ¿Quisiste decir 'bien'?"`.
fn extract_typo_fix(message: &str) -> Option<QuickFix> {
    let (_, after_no) = message.split_once("no tiene '")?;
    let (bad, rest) = after_no.split_once("'. ¿Quisiste decir '")?;
    let (good, _) = rest.split_once("'?")?;
    if bad.is_empty() || good.is_empty() {
        return None;
    }
    Some(QuickFix {
        label: format!("Corregir → {good}"),
        old_text: bad.to_owned(),
        new_text: good.to_owned(),
    })
}

/// Modo aula: `import` de módulos que no están en la lista de `proyecto.json`.
fn forbidden_imports(rel: &str, text: &str, files: &ProjectFiles) -> Vec<Problem> {
    let Some(allowed) = &files.allowed_modules else {
        return Vec::new();
    };
    let ok = |module: &str| {
        module == "motor"
            || allowed.iter().any(|a| a == module)
            || files.scripts.iter().any(|s| {
                s.strip_prefix("scripts/")
                    .and_then(|s| s.strip_suffix(".py"))
                    .is_some_and(|s| s == module || s.starts_with(&format!("{module}/")))
            })
    };
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let code = line.split('#').next().unwrap_or("").trim();
        let modules: Vec<&str> = if let Some(rest) = code.strip_prefix("import ") {
            rest.split(',')
                .filter_map(|part| part.split_whitespace().next())
                .collect()
        } else if let Some(rest) = code.strip_prefix("from ") {
            rest.split_whitespace().next().into_iter().collect()
        } else {
            Vec::new()
        };
        for module in modules {
            let top = module.split('.').next().unwrap_or(module);
            if top.is_empty() || module.starts_with('.') || ok(top) {
                continue;
            }
            let mut list: Vec<&str> = allowed.iter().map(String::as_str).collect();
            list.push("motor");
            list.sort_unstable();
            out.push(Problem {
                rel: rel.to_owned(),
                line: i + 1,
                column: line.find(top).map_or(0, |c| c + 1),
                message: format!(
                    "en esta clase no se usa el módulo «{top}» (se pueden usar: {})",
                    list.join(", ")
                ),
                severity: Severity::Error,
                fix: None,
            });
        }
    }
    out
}

/// Textos del script que parecen rutas del proyecto (`"escenas/x.json"`,
/// `"sonidos/salto.wav"`) o prefabs de `Scene.spawn("nombre")` que no existen.
fn missing_files_in_strings(
    rel: &str,
    text: &str,
    root: &Path,
    files: &ProjectFiles,
) -> Vec<Problem> {
    let mut out = Vec::new();
    for (range, kind) in crate::highlight::tokenize(text) {
        if kind != crate::highlight::Kind::String {
            continue;
        }
        let literal = &text[range.clone()];
        // Solo textos fijos: nada de f"..." ni textos con {variables}.
        if !literal.starts_with(['"', '\'']) || literal.contains('{') {
            continue;
        }
        let inner = literal.trim_matches(|c| c == '"' || c == '\'');
        let before = &text[..range.start];
        let line = before.matches('\n').count() + 1;
        let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
        let is_path = inner.contains('/')
            && !inner.contains(' ')
            && [".json", ".png", ".wav", ".ogg"]
                .iter()
                .any(|ext| inner.to_lowercase().ends_with(ext));
        if is_path && !full(root, inner).is_file() {
            out.push(Problem {
                rel: rel.to_owned(),
                line,
                column,
                message: format!("no existe el archivo «{inner}»"),
                severity: Severity::Warning,
                fix: None,
            });
        }
        let spawn = before.trim_end().ends_with("spawn(");
        if spawn && !inner.is_empty() && !files.prefabs.iter().any(|p| p == inner) {
            let fix = closest(inner, files.prefabs.iter().map(String::as_str)).map(|s| QuickFix {
                label: format!("Corregir → {s}"),
                old_text: inner.to_owned(),
                new_text: s.to_owned(),
            });
            out.push(Problem {
                rel: rel.to_owned(),
                line,
                column,
                message: missing_prefab(inner, files),
                severity: Severity::Warning,
                fix,
            });
        }
    }
    out
}

fn missing_prefab(name: &str, files: &ProjectFiles) -> String {
    match closest(name, files.prefabs.iter().map(String::as_str)) {
        Some(s) => {
            format!("no existe el prefab «{name}» (prefabs/{name}.json). ¿Quisiste decir «{s}»?")
        }
        None => format!("no existe el prefab «{name}» (prefabs/{name}.json)"),
    }
}

/// Revisa todo el proyecto (los archivos guardados).
pub fn check_project(
    root: &Path,
    files: &ProjectFiles,
    checker: Option<&SyntaxChecker>,
    api: &Api,
) -> Vec<Problem> {
    let mut out = Vec::new();
    for rel in &files.scripts {
        if let Ok(text) = std::fs::read_to_string(full(root, rel)) {
            out.extend(check_script(rel, &text, checker, api, root, files));
        }
    }
    let mut json_files = vec!["proyecto.json".to_owned()];
    json_files.extend(files.scenes.iter().cloned());
    json_files.extend(files.prefabs.iter().map(|p| format!("prefabs/{p}.json")));
    for rel in json_files {
        let Ok(text) = std::fs::read_to_string(full(root, &rel)) else {
            if rel == "proyecto.json" {
                out.push(problem(
                    &rel,
                    1,
                    "falta proyecto.json".to_owned(),
                    Severity::Error,
                ));
            }
            continue;
        };
        out.extend(check_json(&rel, &text, root, files));
    }
    out
}

fn problem(rel: &str, line: usize, message: String, severity: Severity) -> Problem {
    Problem {
        rel: rel.to_owned(),
        line,
        column: 0,
        message,
        severity,
        fix: None,
    }
}

/// Revisa un archivo JSON del proyecto: que se pueda leer y que lo que nombra exista.
pub fn check_json(rel: &str, text: &str, root: &Path, files: &ProjectFiles) -> Vec<Problem> {
    let value: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => {
            return vec![Problem {
                rel: rel.to_owned(),
                line: e.line().max(1),
                column: e.column(),
                message: json_error_es(&e),
                severity: Severity::Error,
                fix: None,
            }];
        }
    };
    let mut out = Vec::new();
    let line_of = |needle: &str| {
        text.find(&format!("\"{needle}\""))
            .map_or(1, |at| text[..at].matches('\n').count() + 1)
    };
    if rel == "proyecto.json" {
        if let Some(scene) = value.get("escena").and_then(Value::as_str)
            && !full(root, scene).is_file()
        {
            out.push(problem(
                rel,
                line_of(scene),
                format!("la escena inicial «{scene}» no existe"),
                Severity::Error,
            ));
        }
        return out;
    }
    let mut refs = Vec::new();
    collect_refs(&value, None, &mut refs);
    for r in refs {
        match r {
            Ref::Prefab(name) => {
                if !files.prefabs.contains(&name) {
                    out.push(problem(
                        rel,
                        line_of(&name),
                        missing_prefab(&name, files),
                        Severity::Error,
                    ));
                }
            }
            Ref::File(path) => {
                if !full(root, &path).is_file() {
                    out.push(problem(
                        rel,
                        line_of(&path),
                        format!("no existe el archivo «{path}»"),
                        Severity::Error,
                    ));
                }
            }
            Ref::Script(spec) => {
                if let Some(message) = script_problem(&spec, root) {
                    out.push(problem(rel, line_of(&spec), message, Severity::Error));
                }
            }
        }
    }
    out
}

enum Ref {
    Prefab(String),
    File(String),
    Script(String),
}

fn collect_refs(value: &Value, key: Option<&str>, out: &mut Vec<Ref>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                match (k.as_str(), v) {
                    ("prefab", Value::String(name)) => out.push(Ref::Prefab(name.clone())),
                    ("script", Value::String(spec)) => out.push(Ref::Script(spec.clone())),
                    ("script", Value::Object(obj)) => {
                        if let Some(spec) = obj.get("clase").and_then(Value::as_str) {
                            out.push(Ref::Script(spec.to_owned()));
                        }
                    }
                    _ => collect_refs(v, Some(k), out),
                }
            }
        }
        Value::Array(items) => {
            for v in items {
                collect_refs(v, key, out);
            }
        }
        Value::String(s) => {
            let lower = s.to_lowercase();
            let is_file = s.contains('/')
                && [".png", ".wav", ".ogg", ".ttf", ".otf"]
                    .iter()
                    .any(|ext| lower.ends_with(ext));
            let is_scene = key.is_some() && s.contains('/') && lower.ends_with(".json");
            if is_file || is_scene {
                out.push(Ref::File(s.clone()));
            }
        }
        _ => {}
    }
}

/// `"jugador.Jugador"` → ¿existe `scripts/jugador.py` y define `class Jugador`?
fn script_problem(spec: &str, root: &Path) -> Option<String> {
    let Some((module, class)) = spec.rsplit_once('.') else {
        return Some(format!(
            "«{spec}» debe ser «archivo.Clase» (por ejemplo «jugador.Jugador»)"
        ));
    };
    let rel = format!("scripts/{}.py", module.replace('.', "/"));
    let Ok(text) = std::fs::read_to_string(full(root, &rel)) else {
        return Some(format!("no existe el script {rel} (para «{spec}»)"));
    };
    let classes: Vec<&str> = text
        .lines()
        .filter_map(|l| l.strip_prefix("class "))
        .map(|l| l.split(['(', ':']).next().unwrap_or("").trim())
        .collect();
    if classes.contains(&class) {
        return None;
    }
    Some(match closest(class, classes.iter().copied()) {
        Some(s) => format!("{rel} no tiene la clase {class}. ¿Quisiste decir {s}?"),
        None => format!("{rel} no tiene la clase {class}"),
    })
}

/// Explica en español un error de lectura de JSON.
pub fn json_error_es(e: &serde_json::Error) -> String {
    let raw = e.to_string();
    let raw = raw.split(" at line ").next().unwrap_or(&raw);
    let known: &[(&str, &str)] = &[
        ("expected `,` or `}`", "falta una coma o una '}'"),
        ("expected `,` or `]`", "falta una coma o un ']'"),
        ("trailing comma", "sobra una coma antes de cerrar"),
        (
            "EOF while parsing",
            "el archivo termina antes de tiempo: falta cerrar algo",
        ),
        (
            "key must be a string",
            "las claves van entre comillas dobles: \"clave\"",
        ),
        (
            "expected value",
            "falta un valor (o hay un carácter que sobra)",
        ),
        ("expected `:`", "falta ':' entre la clave y el valor"),
        (
            "control character",
            "hay un salto de línea dentro de un texto",
        ),
        (
            "invalid escape",
            "barra invertida no válida dentro de un texto (en las rutas usa /)",
        ),
        ("trailing characters", "sobra algo después del final"),
        ("invalid number", "número mal escrito"),
        (
            "expected ident",
            "palabra no válida (¿true, false o null mal escritos?)",
        ),
    ];
    known.iter().find(|(en, _)| raw.contains(en)).map_or_else(
        || format!("JSON no válido: {raw}"),
        |(_, es)| (*es).to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(std::path::PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn temp(name: &str, files: &[(&str, &str)]) -> Temp {
        let dir = std::env::temp_dir()
            .join("motor_ide_pruebas")
            .join(format!("revisar-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (rel, text) in files {
            let path = full(&dir, rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Temp(dir)
    }

    #[test]
    fn revisa_json_y_referencias() {
        let t = temp(
            "json",
            &[
                ("proyecto.json", r#"{ "escena": "escenas/a.json" }"#),
                (
                    "escenas/a.json",
                    "{\n  \"entidades\": [\n    { \"prefab\": \"monedaa\" },\n    { \"componentes\": { \"script\": \"jugador.Jugadr\", \"sprite\": { \"imagen\": \"imagenes/no.png\" } } }\n  ]\n}",
                ),
                ("escenas/rota.json", "{\n  \"a\": 1,\n}"),
                ("prefabs/moneda.json", r#"{ "componentes": {} }"#),
                ("scripts/jugador.py", "class Jugador(Script):\n    pass\n"),
            ],
        );
        let files = ProjectFiles::scan(&t.0);
        let api = Api::default();
        let problems = check_project(&t.0, &files, None, &api);
        let msgs: Vec<_> = problems
            .iter()
            .map(|p| format!("{}:{} {}", p.rel, p.line, p.message))
            .collect();
        assert_eq!(
            msgs,
            [
                "escenas/a.json:3 no existe el prefab «monedaa» (prefabs/monedaa.json). ¿Quisiste decir «moneda»?",
                "escenas/a.json:4 scripts/jugador.py no tiene la clase Jugadr. ¿Quisiste decir Jugador?",
                "escenas/a.json:4 no existe el archivo «imagenes/no.png»",
                "escenas/rota.json:3 sobra una coma antes de cerrar",
            ]
        );
    }

    #[test]
    fn revisa_scripts() {
        let t = temp(
            "scripts",
            &[("prefabs/limo.json", "{}"), ("escenas/n1.json", "{}")],
        );
        let files = ProjectFiles::scan(&t.0);
        let api = Api::default();
        let checker: SyntaxChecker = Arc::new(|text: &str, _: &str| {
            Ok(text
                .contains("def f()\n")
                .then(|| (2, 12, "falta ':'".to_owned())))
        });
        let bad = check_script(
            "scripts/a.py",
            "x = 1\ndef f()\n",
            Some(&checker),
            &api,
            &t.0,
            &files,
        );
        assert_eq!(bad.len(), 1);
        assert_eq!((bad[0].line, bad[0].severity), (2, Severity::Error));
        let code = "Scene.load(\"escenas/n2.json\")\nScene.load(\"escenas/n1.json\")\nScene.spawn(\"lmo\")\n";
        let warn = check_script("scripts/a.py", code, Some(&checker), &api, &t.0, &files);
        let msgs: Vec<_> = warn.iter().map(|p| (p.line, p.message.as_str())).collect();
        assert_eq!(
            msgs,
            [
                (1, "no existe el archivo «escenas/n2.json»"),
                (
                    3,
                    "no existe el prefab «lmo» (prefabs/lmo.json). ¿Quisiste decir «limo»?"
                ),
            ]
        );
    }

    #[test]
    fn modo_aula_avisa_de_modulos_no_permitidos() {
        let t = temp(
            "aula",
            &[
                (
                    "proyecto.json",
                    r#"{ "aula": { "modulos": ["math", "random"] } }"#,
                ),
                ("scripts/ayuda.py", "x = 1\n"),
            ],
        );
        let files = ProjectFiles::scan(&t.0);
        assert_eq!(
            files.allowed_modules.as_deref(),
            Some(&["math".to_owned(), "random".to_owned()][..])
        );
        let code = "import math, os\nfrom motor import Script\nfrom random import randint\nimport ayuda\nfrom collections.abc import Sequence  # no\nfrom . import algo\n";
        let found = check_script("scripts/a.py", code, None, &Api::default(), &t.0, &files);
        let msgs: Vec<_> = found
            .iter()
            .map(|p| (p.line, p.column, p.message.as_str()))
            .collect();
        assert_eq!(
            msgs,
            [
                (
                    1,
                    14,
                    "en esta clase no se usa el módulo «os» (se pueden usar: math, motor, random)"
                ),
                (
                    5,
                    6,
                    "en esta clase no se usa el módulo «collections» (se pueden usar: math, motor, random)"
                ),
            ]
        );
    }
}
