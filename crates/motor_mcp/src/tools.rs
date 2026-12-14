//! Las herramientas que ve el agente: definición (nombre, descripción y
//! esquema de los argumentos) y lo que hace cada una.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use motor_ide::api::Api;
use motor_ide::check::{Problem, Severity, SyntaxChecker, check_json, check_project, check_script};
use motor_ide::journal;
use motor_ide::json_fmt::to_pretty;
use motor_ide::project::{ProjectFiles, class_name, full, list, valid_name};
use motor_python::{PROJECT_FILE, STUB};
use serde_json::{Value, json};

use crate::Options;
use crate::run::{RunRequest, format_report, run_child, screenshot};
use crate::scenes;

/// Guía de los formatos JSON y de los scripts, para el agente.
const JSON_GUIDE: &str = include_str!("guia_json.md");

/// Resultado de una herramienta.
enum Out {
    Text(String),
    Image(Vec<u8>, String),
}

struct ToolDef {
    name: &'static str,
    title: &'static str,
    description: &'static str,
    schema: Value,
    /// ¿Cambia archivos del proyecto?
    writes: bool,
}

fn motivo() -> Value {
    json!({ "type": "string", "description": "Qué haces y para qué, en pocas palabras (se muestra en el historial del IDE)." })
}

fn scene_arg() -> Value {
    json!({ "type": "string", "description": "Ruta de la escena (por defecto, la escena inicial del proyecto)." })
}

fn position_args() -> (Value, Value) {
    (
        json!({ "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2,
                "description": "[x, y] en el mundo (y hacia arriba)." }),
        json!({ "type": "array", "items": { "type": "integer", "minimum": 0 }, "minItems": 2, "maxItems": 2,
                "description": "[col, fila] del mapa: la entidad se coloca en el centro de esa celda (fila 0 = arriba)." }),
    )
}

fn defs() -> Vec<ToolDef> {
    let (pos, cell) = position_args();
    vec![
        ToolDef {
            name: "info_proyecto",
            title: "Información del proyecto",
            description: "Resumen del proyecto: título, escena inicial, escenas, prefabs, scripts (con sus clases), imágenes y sonidos. Empieza por aquí.",
            schema: json!({ "type": "object", "properties": {} }),
            writes: false,
        },
        ToolDef {
            name: "referencia_api",
            title: "Referencia de la API",
            description: "API de Python del motor (motor.pyi) y formatos JSON. Sin argumentos devuelve el stub completo; con «objeto» solo esa parte: Input, Draw, Scene, Camera, Audio, Time, Game, Vec2, Entity, Script, Key... o «json» para escenas, prefabs y componentes.",
            schema: json!({ "type": "object", "properties": {
                "objeto": { "type": "string", "description": "Input, Vec2, Script... o json." } } }),
            writes: false,
        },
        ToolDef {
            name: "leer_archivo",
            title: "Leer un archivo",
            description: "Lee un archivo del proyecto (texto, o una imagen PNG que se devuelve como imagen).",
            schema: json!({ "type": "object", "required": ["ruta"], "properties": {
                "ruta": { "type": "string", "description": "Ruta relativa al proyecto, como scripts/jugador.py." } } }),
            writes: false,
        },
        ToolDef {
            name: "revisar_proyecto",
            title: "Revisar el proyecto",
            description: "Revisa todo como el IDE antes de ejecutar: sintaxis de los scripts, nombres de la API mal escritos, JSON, y prefabs, imágenes, sonidos y scripts que no existen.",
            schema: json!({ "type": "object", "properties": {} }),
            writes: false,
        },
        ToolDef {
            name: "ver_escena",
            title: "Ver una escena",
            description: "Muestra una escena: leyenda, mapa con números de fila y columna, entidades sueltas (con su índice y celda) y cómo se calculan las coordenadas. Úsala antes de cambiar un mapa.",
            schema: json!({ "type": "object", "properties": { "escena": scene_arg() } }),
            writes: false,
        },
        ToolDef {
            name: "ejecutar_juego",
            title: "Ejecutar el juego (sin ventana)",
            description: "Ejecuta el juego sin ventana durante unos segundos simulados, pulsando las teclas que digas, y devuelve: si hubo errores (con archivo, línea y pista), lo que escribieron print() y el motor (con el segundo en que pasó), las posiciones de las entidades que sigas y el estado final de las entidades (posición, etiquetas y campos de sus scripts). Úsala para comprobar cada cambio.",
            schema: json!({ "type": "object", "properties": {
                "segundos": { "type": "number", "minimum": 0.05, "maximum": 120, "description": "Segundos de juego (por defecto 3)." },
                "escena": scene_arg(),
                "teclas": { "type": "array", "description": "Teclas pulsadas durante un intervalo.", "items": { "type": "object", "required": ["tecla"], "properties": {
                    "tecla": { "type": "string", "description": "A..Z, 0..9, SPACE, LEFT, RIGHT, UP, DOWN, ENTER, ESCAPE, SHIFT..." },
                    "desde": { "type": "number", "description": "Segundo en que se pulsa (0)." },
                    "hasta": { "type": "number", "description": "Segundo en que se suelta (al final)." } } } },
                "seguir": { "type": "array", "items": { "type": "string" }, "description": "Nombres o etiquetas de entidades cuya posición se apunta." },
                "cada": { "type": "number", "description": "Cada cuántos segundos se apuntan las posiciones (0.5)." } } }),
            writes: false,
        },
        ToolDef {
            name: "medir_rendimiento",
            title: "Medir el rendimiento (sin ventana)",
            description: "Ejecuta el juego sin ventana como ejecutar_juego y mide cuánto tarda cada parte del cuadro: lógica, física, cada clase de script (con cuántas entidades la usan) y el dibujo. Devuelve la media y el peor cuadro, los scripts más lentos y pistas. Úsala cuando el juego vaya lento o antes de poner muchas entidades con script. La GPU no se mide (para eso, F3 dentro del juego).",
            schema: json!({ "type": "object", "properties": {
                "segundos": { "type": "number", "minimum": 0.5, "maximum": 60, "description": "Segundos de juego (por defecto 5)." },
                "escena": scene_arg(),
                "teclas": { "type": "array", "description": "Teclas pulsadas durante un intervalo (como en ejecutar_juego).", "items": { "type": "object", "required": ["tecla"], "properties": {
                    "tecla": { "type": "string" },
                    "desde": { "type": "number" },
                    "hasta": { "type": "number" } } } } } }),
            writes: false,
        },
        ToolDef {
            name: "captura",
            title: "Captura de pantalla",
            description: "Abre el juego con ventana un momento y devuelve una captura (PNG) a los segundos indicados. Necesita pantalla y tarjeta gráfica; para comprobar lógica usa ejecutar_juego, que es más rápido.",
            schema: json!({ "type": "object", "properties": {
                "segundos": { "type": "number", "minimum": 0.1, "maximum": 60, "description": "Cuándo se hace la captura (1)." },
                "escena": scene_arg() } }),
            writes: false,
        },
        ToolDef {
            name: "historial_cambios",
            title: "Historial de cambios",
            description: "Los últimos cambios hechos con estas herramientas (número, archivo, qué se hizo y si se deshizo).",
            schema: json!({ "type": "object", "properties": {} }),
            writes: false,
        },
        ToolDef {
            name: "escribir_archivo",
            title: "Escribir un archivo",
            description: "Crea o sustituye un archivo de texto del proyecto (.py, .json, .md o .txt) y lo revisa: devuelve los errores que encuentre (sintaxis, API, JSON, referencias). El cambio queda en el historial y se puede deshacer.",
            schema: json!({ "type": "object", "required": ["ruta", "contenido"], "properties": {
                "ruta": { "type": "string", "description": "Ruta relativa al proyecto, como scripts/limo.py o prefabs/limo.json." },
                "contenido": { "type": "string", "description": "El texto completo del archivo." },
                "motivo": motivo() } }),
            writes: true,
        },
        ToolDef {
            name: "crear_script",
            title: "Crear un script",
            description: "Crea scripts/<nombre>.py con una clase que hereda de Script (on_start y on_update vacíos) y dice cómo asignarlo a una entidad. Para escribir el código después, usa escribir_archivo.",
            schema: json!({ "type": "object", "required": ["nombre"], "properties": {
                "nombre": { "type": "string", "description": "Nombre del archivo sin .py, en minúsculas: limo, puerta_secreta." },
                "clase": { "type": "string", "description": "Nombre de la clase (por defecto, el del archivo en CamelCase)." },
                "descripcion": { "type": "string", "description": "Qué hace (será el docstring)." },
                "motivo": motivo() } }),
            writes: true,
        },
        ToolDef {
            name: "crear_escena",
            title: "Crear una escena",
            description: "Crea una escena nueva con un mapa vacío rodeado de muro ('#', tile 0, sólido).",
            schema: json!({ "type": "object", "required": ["ruta"], "properties": {
                "ruta": { "type": "string", "description": "escenas/<nombre>.json" },
                "nombre": { "type": "string" },
                "ancho": { "type": "integer", "minimum": 3, "description": "Columnas (20)." },
                "alto": { "type": "integer", "minimum": 3, "description": "Filas (12)." },
                "imagen": { "type": "string", "description": "Hoja de tiles (por defecto, la de la escena inicial)." },
                "tile": { "type": "array", "items": { "type": "integer" }, "description": "Tamaño de un tile en la hoja [w, h] (16, 16)." },
                "inicial": { "type": "boolean", "description": "Hacerla la escena con la que empieza el juego." },
                "motivo": motivo() } }),
            writes: true,
        },
        ToolDef {
            name: "pintar_mapa",
            title: "Pintar el mapa",
            description: "Cambia celdas del mapa de una escena con letras de la leyenda ('.' = vacía): celdas sueltas, rectángulos (rellenos o solo el borde), todas las filas a la vez o el tamaño del mapa.",
            schema: json!({ "type": "object", "properties": {
                "escena": scene_arg(),
                "celdas": { "type": "array", "items": { "type": "object", "required": ["col", "fila", "letra"], "properties": {
                    "col": { "type": "integer", "minimum": 0 }, "fila": { "type": "integer", "minimum": 0 }, "letra": { "type": "string" } } } },
                "rectangulos": { "type": "array", "items": { "type": "object", "required": ["col", "fila", "ancho", "alto", "letra"], "properties": {
                    "col": { "type": "integer", "minimum": 0 }, "fila": { "type": "integer", "minimum": 0 },
                    "ancho": { "type": "integer", "minimum": 1 }, "alto": { "type": "integer", "minimum": 1 },
                    "letra": { "type": "string" }, "solo_borde": { "type": "boolean" } } } },
                "filas": { "type": "array", "items": { "type": "string" }, "description": "Sustituye el mapa entero (fila 0 = arriba)." },
                "tamano": { "type": "array", "items": { "type": "integer" }, "description": "Nuevo tamaño [ancho, alto] (lo nuevo queda vacío)." },
                "motivo": motivo() } }),
            writes: true,
        },
        ToolDef {
            name: "editar_leyenda",
            title: "Editar la leyenda",
            description: "Crea o cambia una letra de la leyenda del mapa: qué tile dibuja, si es sólida, qué prefab crea y otros componentes. Con «quitar» la elimina (y vacía sus celdas).",
            schema: json!({ "type": "object", "required": ["letra"], "properties": {
                "escena": scene_arg(),
                "letra": { "type": "string", "description": "Un carácter (no '.' ni espacio)." },
                "tile": { "type": ["integer", "null"], "description": "Número del tile en la hoja (null: ninguno)." },
                "solido": { "type": "boolean" },
                "prefab": { "type": ["string", "null"], "description": "Prefab que se crea en cada celda con esta letra." },
                "componentes": { "type": ["object", "null"] },
                "quitar": { "type": "boolean" },
                "motivo": motivo() } }),
            writes: true,
        },
        ToolDef {
            name: "colocar_entidad",
            title: "Colocar una entidad",
            description: "Añade una entidad suelta a una escena: un prefab y/o componentes, con nombre, en una posición o en el centro de una celda. «script» y «campos» son un atajo para el componente script.",
            schema: json!({ "type": "object", "properties": {
                "escena": scene_arg(),
                "prefab": { "type": "string" },
                "nombre": { "type": "string", "description": "Para encontrarla con Scene.find y seguirla en ejecutar_juego." },
                "posicion": pos.clone(),
                "celda": cell.clone(),
                "componentes": { "type": "object", "description": "Componentes (ver referencia_api con objeto «json»)." },
                "script": { "type": "string", "description": "modulo.Clase" },
                "campos": { "type": "object", "description": "Valores de los campos del script." },
                "motivo": motivo() } }),
            writes: true,
        },
        ToolDef {
            name: "editar_entidad",
            title: "Editar una entidad",
            description: "Cambia una entidad suelta de una escena (por índice o nombre): nombre, posición, prefab o componentes. Los componentes se mezclan con los que tenía; un valor null quita ese campo o componente.",
            schema: json!({ "type": "object", "required": ["entidad"], "properties": {
                "escena": scene_arg(),
                "entidad": { "type": ["integer", "string"], "description": "Índice (de ver_escena) o nombre." },
                "nombre": { "type": ["string", "null"] },
                "posicion": pos,
                "celda": cell,
                "prefab": { "type": ["string", "null"] },
                "componentes": { "type": "object" },
                "script": { "type": "string" },
                "campos": { "type": "object" },
                "motivo": motivo() } }),
            writes: true,
        },
        ToolDef {
            name: "quitar_entidad",
            title: "Quitar una entidad",
            description: "Quita una entidad suelta de una escena (por índice o nombre).",
            schema: json!({ "type": "object", "required": ["entidad"], "properties": {
                "escena": scene_arg(),
                "entidad": { "type": ["integer", "string"] },
                "motivo": motivo() } }),
            writes: true,
        },
        ToolDef {
            name: "deshacer_cambio",
            title: "Deshacer un cambio",
            description: "Deja un archivo como estaba antes de un cambio hecho con estas herramientas (por defecto, el último). Los cambios posteriores al mismo archivo también se deshacen.",
            schema: json!({ "type": "object", "properties": {
                "id": { "type": "integer", "description": "Número del cambio (de historial_cambios)." } } }),
            writes: true,
        },
    ]
}

fn text(s: impl Into<String>) -> Result<Out, String> {
    Ok(Out::Text(s.into()))
}

fn arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
}

/// Ruta relativa limpia y dentro del proyecto (sin `..` ni carpetas ocultas).
fn clean_rel(rel: &str) -> Result<String, String> {
    let rel = rel.trim().replace('\\', "/");
    let rel = rel.trim_start_matches("./");
    let bad = rel.is_empty()
        || rel.starts_with('/')
        || rel.contains(':')
        || rel
            .split('/')
            .any(|p| p.is_empty() || p == ".." || p.starts_with('.'));
    if bad {
        return Err(format!(
            "ruta no válida: «{rel}». Usa rutas relativas al proyecto, como scripts/jugador.py"
        ));
    }
    Ok(rel.to_owned())
}

fn format_problems(problems: &[Problem]) -> String {
    let mut out = String::new();
    for p in problems {
        let icon = match p.severity {
            Severity::Error => "❌ error",
            Severity::Warning => "⚠ aviso",
        };
        let at = if p.column > 0 {
            format!("{}:{}:{}", p.rel, p.line, p.column)
        } else {
            format!("{}:{}", p.rel, p.line)
        };
        out.push_str(&format!("{icon} {at}: {}\n", p.message));
    }
    out
}

fn ago(time: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let s = now.saturating_sub(time);
    match s {
        0..60 => format!("hace {s} s"),
        60..3600 => format!("hace {} min", s / 60),
        3600..86400 => format!("hace {} h", s / 3600),
        _ => format!("hace {} días", s / 86400),
    }
}

/// Las herramientas y lo que necesitan.
pub struct Tools {
    root: PathBuf,
    motor_exe: PathBuf,
    api: Api,
    checker: SyntaxChecker,
    hints: bool,
}

impl Tools {
    /// Prepara las herramientas para un proyecto.
    pub fn new(options: Options) -> Result<Self, String> {
        let root = std::path::absolute(&options.root).map_err(|e| e.to_string())?;
        let config = root.join(PROJECT_FILE);
        let text = std::fs::read_to_string(&config).map_err(|_| {
            format!(
                "{} no es un proyecto del motor (falta {PROJECT_FILE})",
                root.display()
            )
        })?;
        let hints = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| {
                v.get("asistente")
                    .and_then(Value::as_str)
                    .map(|m| m == "pistas")
            })
            .unwrap_or(false);
        let checker: SyntaxChecker = Arc::new(|text: &str, rel: &str| {
            motor_python::check_syntax(text, rel)
                .map(|issue| issue.map(|i| (i.line, i.column, i.message)))
        });
        Ok(Self {
            root,
            motor_exe: options.motor_exe,
            api: Api::parse(STUB),
            checker,
            hints,
        })
    }

    /// Carpeta del proyecto.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Instrucciones para el agente (se mandan al conectarse).
    pub fn instructions(&self) -> String {
        let files = ProjectFiles::scan(&self.root);
        let mut out = format!(
            "Este servidor trabaja con «{}», un juego 2D hecho con Motor (núcleo en Rust, juego en Python), \
             en {}.\n\n",
            files.title,
            self.root.display()
        );
        if self.hints {
            out.push_str(
                "MODO PISTAS (docente): la persona está aprendiendo a programar. NO escribas la solución \
                 ni bloques de código completos. Explica qué pasa y por qué, señala el archivo, la línea o \
                 el concepto, haz preguntas que le ayuden a pensar y da pistas de menos a más concretas. \
                 Puedes leer archivos, revisar el proyecto y ejecutar el juego para diagnosticar; las \
                 herramientas que cambian archivos están desactivadas.\n\n",
            );
        }
        out.push_str(
            "Cómo trabajar:\n\
             1. info_proyecto para ver qué hay y referencia_api para la API de Python (objeto «json» para \
             escenas, prefabs y componentes).\n\
             2. ver_escena antes de tocar un mapa: muestra filas y columnas numeradas y las coordenadas.\n",
        );
        if !self.hints {
            out.push_str(
                "3. Cambia con escribir_archivo, crear_script y las herramientas de escena (pintar_mapa, \
                 editar_leyenda, colocar_entidad, editar_entidad, quitar_entidad). Cada una revisa lo que \
                 escribe y avisa de los errores; corrígelos antes de seguir. Pon un «motivo» corto.\n\
                 4. Comprueba SIEMPRE el resultado con ejecutar_juego (sin ventana: simula teclas, sigue \
                 entidades y devuelve errores, print() y el estado final). captura devuelve una imagen.\n\
                 Si el juego va lento (o vas a poner muchas entidades con script), medir_rendimiento dice \
                 qué parte y qué script tardan más.\n\
                 Cada cambio queda en el historial: la persona lo ve en el IDE y puede deshacerlo \
                 (también deshacer_cambio). No borres ni rehagas lo que no te pidan.\n",
            );
        } else {
            out.push_str(
                "3. Para diagnosticar, revisar_proyecto y ejecutar_juego (errores, print() y estado final); \
                 si va lento, medir_rendimiento.\n",
            );
        }
        out.push_str(
            "\nConvenciones: los scripts están en scripts/ y son clases que heredan de motor.Script \
             (on_start, on_update(dt), on_collision(otra)...). La API de Python usa nombres en inglés \
             (Input, Scene, Vec2...); los nombres del juego, los textos y las claves de los JSON van en \
             español. Las entidades se asignan a un script con el componente \"script\": \"modulo.Clase\".",
        );
        out
    }

    /// Definiciones para `tools/list`.
    pub fn list(&self) -> Vec<Value> {
        defs()
            .into_iter()
            .filter(|d| !(self.hints && d.writes))
            .map(|d| {
                json!({
                    "name": d.name,
                    "title": d.title,
                    "description": d.description,
                    "inputSchema": d.schema,
                    "annotations": {
                        "title": d.title,
                        "readOnlyHint": !d.writes,
                        "destructiveHint": d.writes && matches!(d.name, "escribir_archivo" | "quitar_entidad" | "pintar_mapa" | "deshacer_cambio"),
                        "idempotentHint": !d.writes,
                        "openWorldHint": false,
                    },
                })
            })
            .collect()
    }

    /// Ejecuta `tools/call`.
    pub fn call(&mut self, params: &Value) -> Result<Value, (i64, String)> {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .ok_or((-32602, "falta el nombre de la herramienta".to_owned()))?;
        let empty = json!({});
        let args = params.get("arguments").unwrap_or(&empty);
        let Some(def) = defs().into_iter().find(|d| d.name == name) else {
            return Err((-32602, format!("herramienta desconocida: {name}")));
        };
        let result = if self.hints && def.writes {
            Err("el proyecto está en modo pistas (\"asistente\": \"pistas\" en proyecto.json): \
                 no se pueden cambiar archivos. Explica a la persona qué cambiar y deja que lo haga ella."
                .to_owned())
        } else {
            self.run_tool(name, args)
        };
        log::info!(
            "herramienta {name}: {}",
            if result.is_ok() { "bien" } else { "error" }
        );
        Ok(match result {
            Ok(Out::Text(t)) => {
                json!({ "content": [{ "type": "text", "text": t }], "isError": false })
            }
            Ok(Out::Image(png, t)) => json!({
                "content": [
                    { "type": "image", "data": crate::base64::encode(&png), "mimeType": "image/png" },
                    { "type": "text", "text": t },
                ],
                "isError": false,
            }),
            Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
        })
    }

    fn run_tool(&mut self, name: &str, args: &Value) -> Result<Out, String> {
        match name {
            "info_proyecto" => self.info(),
            "referencia_api" => self.api_reference(arg(args, "objeto")),
            "leer_archivo" => self.read(args),
            "revisar_proyecto" => self.check_all(),
            "ver_escena" => {
                let rel = self.scene_rel(args)?;
                let value = self.load_json(&rel)?;
                let start = ProjectFiles::scan(&self.root).start_scene;
                text(scenes::describe(&rel, &value, &start))
            }
            "ejecutar_juego" => self.run_game(args),
            "medir_rendimiento" => self.measure(args),
            "captura" => {
                let scene = match arg(args, "escena") {
                    Some(s) => Some(clean_rel(s)?),
                    None => None,
                };
                let seconds = args.get("segundos").and_then(Value::as_f64).unwrap_or(1.0) as f32;
                let png = screenshot(&self.motor_exe, &self.root, scene.as_deref(), seconds)?;
                Ok(Out::Image(png, format!("Captura a los {seconds} s.")))
            }
            "historial_cambios" => self.history(),
            "escribir_archivo" => {
                let rel = clean_rel(arg(args, "ruta").ok_or("falta «ruta»")?)?;
                let content = args
                    .get("contenido")
                    .and_then(Value::as_str)
                    .ok_or("falta «contenido»")?;
                let reason =
                    arg(args, "motivo").map_or_else(|| format!("escribir {rel}"), str::to_owned);
                text(self.write(&rel, content, &reason)?)
            }
            "crear_script" => self.create_script(args),
            "crear_escena" => self.create_scene(args),
            "pintar_mapa" => self.edit_scene(args, "pintar el mapa", scenes::paint),
            "editar_leyenda" => self.edit_scene(args, "editar la leyenda", scenes::legend),
            "colocar_entidad" => self.edit_scene(args, "colocar una entidad", scenes::place),
            "editar_entidad" => self.edit_scene(args, "editar una entidad", scenes::edit),
            "quitar_entidad" => self.edit_scene(args, "quitar una entidad", scenes::remove),
            "deshacer_cambio" => {
                let id = match args.get("id").and_then(Value::as_u64) {
                    Some(id) => id,
                    None => {
                        journal::last_active(&self.root)
                            .ok_or("no hay cambios que deshacer")?
                            .id
                    }
                };
                text(format!(
                    "Deshecho el cambio {id}: {}",
                    journal::undo(&self.root, id)?
                ))
            }
            other => Err(format!("herramienta sin implementar: {other}")),
        }
    }

    // --- Lectura ----------------------------------------------------------------------

    fn info(&self) -> Result<Out, String> {
        let files = ProjectFiles::scan(&self.root);
        let mut out = format!("Proyecto «{}» en {}\n", files.title, self.root.display());
        out.push_str(&format!(
            "Modo del asistente: {}\n",
            if self.hints {
                "pistas (solo lectura)"
            } else {
                "libre"
            }
        ));
        out.push_str(&format!("Escena inicial: {}\n", files.start_scene));
        out.push_str(&format!(
            "\nEscenas ({}): {}\n",
            files.scenes.len(),
            files.scenes.join(", ")
        ));
        out.push_str(&format!("\nPrefabs ({}):\n", files.prefabs.len()));
        for p in &files.prefabs {
            let comps = self
                .load_json(&format!("prefabs/{p}.json"))
                .ok()
                .and_then(|v| {
                    v.get("componentes")
                        .and_then(Value::as_object)
                        .map(|m| m.keys().cloned().collect::<Vec<_>>().join(", "))
                })
                .unwrap_or_default();
            out.push_str(&format!("  - {p}: {comps}\n"));
        }
        out.push_str(&format!("\nScripts ({}):\n", files.scripts.len()));
        for s in &files.scripts {
            let classes: Vec<String> = std::fs::read_to_string(full(&self.root, s))
                .unwrap_or_default()
                .lines()
                .filter_map(|l| l.strip_prefix("class "))
                .map(|l| l.split(['(', ':']).next().unwrap_or("").trim().to_owned())
                .collect();
            let module = s
                .trim_start_matches("scripts/")
                .trim_end_matches(".py")
                .replace('/', ".");
            let uses: Vec<String> = classes.iter().map(|c| format!("{module}.{c}")).collect();
            out.push_str(&format!("  - {s}: {}\n", uses.join(", ")));
        }
        out.push_str(&format!(
            "\nImágenes ({}): {}\n",
            files.images.len(),
            files.images.join(", ")
        ));
        let mut sounds = list(&self.root, "sonidos", "wav");
        sounds.extend(list(&self.root, "sonidos", "ogg"));
        out.push_str(&format!(
            "Sonidos ({}): {}\n",
            sounds.len(),
            sounds.join(", ")
        ));
        if self.root.join("AGENTS.md").is_file() {
            out.push_str(
                "\nEl proyecto tiene AGENTS.md con indicaciones: léelo con leer_archivo.\n",
            );
        }
        text(out)
    }

    fn api_reference(&self, object: Option<&str>) -> Result<Out, String> {
        let Some(object) = object else {
            return text(STUB);
        };
        let key = object.trim().trim_end_matches("()");
        if key.eq_ignore_ascii_case("json")
            || key.eq_ignore_ascii_case("escenas")
            || key.eq_ignore_ascii_case("componentes")
        {
            return text(JSON_GUIDE);
        }
        let class = self
            .api
            .globals
            .get(key)
            .cloned()
            .unwrap_or_else(|| key.to_owned());
        let lines: Vec<&str> = STUB.lines().collect();
        let start = lines.iter().position(|l| {
            l.starts_with(&format!("class {class}:")) || l.starts_with(&format!("class {class}("))
        });
        let Some(start) = start else {
            let names: Vec<&String> = self.api.globals.keys().collect();
            return Err(format!(
                "no conozco «{object}». Prueba con: {}, Vec2, Entity, Script, Key, Mouse o json",
                names
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        };
        let end = lines[start + 1..]
            .iter()
            .position(|l| !l.is_empty() && !l.starts_with([' ', '\t']))
            .map_or(lines.len(), |p| start + 1 + p);
        let mut out = lines[start..end].join("\n");
        if class != key {
            out = format!("{key} es el objeto global de la clase {class}:\n\n{out}");
        }
        text(out)
    }

    fn read(&self, args: &Value) -> Result<Out, String> {
        let rel = clean_rel(arg(args, "ruta").ok_or("falta «ruta»")?)?;
        let path = full(&self.root, &rel);
        if path.is_dir() {
            let mut names: Vec<String> = std::fs::read_dir(&path)
                .map_err(|e| e.to_string())?
                .flatten()
                .map(|e| {
                    let n = e.file_name().to_string_lossy().into_owned();
                    if e.path().is_dir() {
                        format!("{n}/")
                    } else {
                        n
                    }
                })
                .filter(|n| !n.starts_with('.'))
                .collect();
            names.sort();
            return text(format!("{rel}/ es una carpeta:\n{}", names.join("\n")));
        }
        let bytes = std::fs::read(&path).map_err(|_| format!("no existe {rel}"))?;
        if rel.to_lowercase().ends_with(".png") {
            let size = if bytes.len() > 24 && &bytes[1..4] == b"PNG" {
                let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
                let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
                format!("{w}×{h} px")
            } else {
                "PNG".to_owned()
            };
            return Ok(Out::Image(bytes, format!("{rel} ({size})")));
        }
        if bytes.len() > 400_000 {
            return Err(format!(
                "{rel} es demasiado grande para leerlo ({} KB)",
                bytes.len() / 1024
            ));
        }
        String::from_utf8(bytes)
            .map(Out::Text)
            .map_err(|_| format!("{rel} no es un archivo de texto"))
    }

    fn check_all(&self) -> Result<Out, String> {
        let files = ProjectFiles::scan(&self.root);
        let problems = check_project(&self.root, &files, Some(&self.checker), &self.api);
        if problems.is_empty() {
            return text("✅ Sin problemas: scripts, escenas, prefabs y proyecto.json están bien.");
        }
        let errors = problems
            .iter()
            .filter(|p| p.severity == Severity::Error)
            .count();
        text(format!(
            "{errors} error(es) y {} aviso(s):\n{}",
            problems.len() - errors,
            format_problems(&problems)
        ))
    }

    fn history(&self) -> Result<Out, String> {
        let changes = journal::list(&self.root);
        if changes.is_empty() {
            return text("Todavía no hay cambios hechos con estas herramientas.");
        }
        let mut out = String::from("Últimos cambios (el más reciente al final):\n");
        for c in changes.iter().rev().take(30).rev() {
            out.push_str(&format!(
                "  {:>3}  {}  {}  {}{}\n",
                c.id,
                ago(c.time),
                c.file,
                c.summary,
                if c.undone { "  (deshecho)" } else { "" }
            ));
        }
        text(out)
    }

    fn run_game(&self, args: &Value) -> Result<Out, String> {
        let request = RunRequest::from_args(&self.root, args)?;
        if let Some(scene) = &request.scene {
            clean_rel(scene)?;
            if !full(&self.root, scene).is_file() {
                return Err(format!("no existe la escena {scene}"));
            }
        }
        let files = ProjectFiles::scan(&self.root);
        let problems: Vec<Problem> =
            check_project(&self.root, &files, Some(&self.checker), &self.api)
                .into_iter()
                .filter(|p| p.severity == Severity::Error)
                .collect();
        let timeout = Duration::from_secs_f32(20.0 + request.seconds * 3.0);
        let report = run_child(&self.motor_exe, &request, timeout)?;
        let mut out = format_report(&report, &request);
        if !problems.is_empty() {
            out = format!(
                "Antes de ejecutar, la revisión encontró {} error(es) (en el IDE no se habría lanzado):\n{}\n{out}",
                problems.len(),
                format_problems(&problems)
            );
        }
        text(out)
    }

    fn measure(&self, args: &Value) -> Result<Out, String> {
        let mut args = if args.is_object() {
            args.clone()
        } else {
            json!({})
        };
        if let Some(map) = args.as_object_mut() {
            map.insert("perfil".to_owned(), Value::Bool(true));
            map.entry("segundos").or_insert(json!(5.0));
        }
        let request = RunRequest::from_args(&self.root, &args)?;
        if let Some(scene) = &request.scene {
            clean_rel(scene)?;
            if !full(&self.root, scene).is_file() {
                return Err(format!("no existe la escena {scene}"));
            }
        }
        let timeout = Duration::from_secs_f32(20.0 + request.seconds * 3.0);
        let report = run_child(&self.motor_exe, &request, timeout)?;
        text(crate::run::format_performance(&report))
    }

    // --- Escritura --------------------------------------------------------------------

    fn load_json(&self, rel: &str) -> Result<Value, String> {
        let text = std::fs::read_to_string(full(&self.root, rel))
            .map_err(|_| format!("no existe {rel}"))?;
        serde_json::from_str(&text).map_err(|e| {
            format!(
                "{rel} no es JSON válido: {}",
                motor_ide::check::json_error_es(&e)
            )
        })
    }

    fn scene_rel(&self, args: &Value) -> Result<String, String> {
        match arg(args, "escena") {
            Some(s) => clean_rel(s),
            None => {
                let start = ProjectFiles::scan(&self.root).start_scene;
                if start.is_empty() {
                    Err("el proyecto no tiene escena inicial: indica «escena»".to_owned())
                } else {
                    Ok(start)
                }
            }
        }
    }

    /// Escribe un archivo (apuntándolo antes en el registro) y lo revisa.
    fn write(&self, rel: &str, content: &str, reason: &str) -> Result<String, String> {
        let lower = rel.to_lowercase();
        if ![".py", ".json", ".md", ".txt"]
            .iter()
            .any(|e| lower.ends_with(e))
        {
            return Err("solo se pueden escribir archivos .py, .json, .md o .txt".to_owned());
        }
        if rel.starts_with("typings/") {
            return Err("typings/ lo genera el motor: no hace falta cambiarlo".to_owned());
        }
        let path = full(&self.root, rel);
        if std::fs::read_to_string(&path).is_ok_and(|old| old == content) {
            return Ok(format!("{rel} ya tenía ese contenido: no se cambió nada."));
        }
        let id = journal::record(&self.root, rel, reason)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, content).map_err(|e| format!("no se pudo escribir {rel}: {e}"))?;
        let files = ProjectFiles::scan(&self.root);
        let problems = if lower.ends_with(".py") {
            check_script(
                rel,
                content,
                Some(&self.checker),
                &self.api,
                &self.root,
                &files,
            )
        } else if lower.ends_with(".json") {
            check_json(rel, content, &self.root, &files)
        } else {
            Vec::new()
        };
        let mut out = format!("Guardado {rel} (cambio {id}).");
        if problems.is_empty() {
            out.push_str(" Revisado: sin problemas.");
        } else {
            out.push_str(&format!(
                "\nLa revisión encontró problemas; corrígelos:\n{}",
                format_problems(&problems)
            ));
        }
        Ok(out)
    }

    fn edit_scene(
        &self,
        args: &Value,
        what: &str,
        op: fn(&mut Value, &Value) -> Result<String, String>,
    ) -> Result<Out, String> {
        let rel = self.scene_rel(args)?;
        let mut value = self.load_json(&rel)?;
        let summary = op(&mut value, args)?;
        let reason = arg(args, "motivo").map_or_else(|| format!("{what} en {rel}"), str::to_owned);
        let saved = self.write(&rel, &to_pretty(&value), &reason)?;
        text(format!("{summary}.\n{saved}"))
    }

    fn create_script(&self, args: &Value) -> Result<Out, String> {
        let name = arg(args, "nombre")
            .ok_or("falta «nombre»")?
            .trim()
            .trim_start_matches("scripts/")
            .trim_end_matches(".py")
            .to_owned();
        if !valid_name(&name) {
            return Err(format!(
                "«{name}» no sirve como nombre de archivo: usa minúsculas, números y guiones bajos (limo, puerta_secreta)"
            ));
        }
        let rel = format!("scripts/{name}.py");
        if full(&self.root, &rel).exists() {
            return Err(format!(
                "{rel} ya existe: léelo con leer_archivo y cámbialo con escribir_archivo"
            ));
        }
        let class = arg(args, "clase").map_or_else(|| class_name(&name), str::to_owned);
        let doc = arg(args, "descripcion").unwrap_or("Describe aquí qué hace.");
        let content = format!(
            "from motor import Script\n\n\nclass {class}(Script):\n    \"\"\"{doc}\"\"\"\n\n    \
             def on_start(self):\n        pass\n\n    def on_update(self, dt):\n        pass\n"
        );
        let reason =
            arg(args, "motivo").map_or_else(|| format!("crear el script {name}"), str::to_owned);
        let saved = self.write(&rel, &content, &reason)?;
        text(format!(
            "{saved}\nÚsalo en una entidad con el componente \"script\": \"{name}.{class}\".\n\n{content}"
        ))
    }

    fn create_scene(&self, args: &Value) -> Result<Out, String> {
        let rel = clean_rel(arg(args, "ruta").ok_or("falta «ruta»")?)?;
        if !rel.ends_with(".json") {
            return Err("la ruta de una escena termina en .json (escenas/nivel2.json)".to_owned());
        }
        if full(&self.root, &rel).exists() {
            return Err(format!("{rel} ya existe"));
        }
        let files = ProjectFiles::scan(&self.root);
        let default_image = self
            .load_json(&files.start_scene)
            .ok()
            .and_then(|v| {
                v.pointer("/tilemap/imagen")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .or_else(|| files.images.first().cloned());
        let value = scenes::new_scene(args, default_image.as_deref())?;
        let reason =
            arg(args, "motivo").map_or_else(|| format!("crear la escena {rel}"), str::to_owned);
        let mut out = self.write(&rel, &to_pretty(&value), &reason)?;
        if args
            .get("inicial")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            let mut config = self.load_json(PROJECT_FILE)?;
            config["escena"] = rel.clone().into();
            let saved = self.write(
                PROJECT_FILE,
                &to_pretty(&config),
                &format!("empezar el juego en {rel}"),
            )?;
            out.push('\n');
            out.push_str(&saved);
        }
        text(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rutas_dentro_del_proyecto() {
        assert_eq!(clean_rel("scripts\\a.py").unwrap(), "scripts/a.py");
        assert_eq!(clean_rel("./escenas/b.json").unwrap(), "escenas/b.json");
        for bad in [
            "",
            "../x.py",
            "/etc/passwd",
            "C:/x.py",
            ".motor/cambios/registro.json",
            "a//b",
        ] {
            assert!(clean_rel(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn todas_las_herramientas_tienen_esquema() {
        for d in defs() {
            assert_eq!(d.schema["type"], "object", "{}", d.name);
            assert!(d.description.len() > 20, "{}", d.name);
        }
    }
}
