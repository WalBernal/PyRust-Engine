//! `motor`: crea, edita, ejecuta y exporta juegos escritos en Python.
//!
//! ```text
//! motor new mi_juego        crea un proyecto nuevo desde la plantilla
//! motor ide [carpeta]       abre el IDE (código, sprites y mapas)
//! motor run [carpeta]       ejecuta un proyecto (con recarga en caliente)
//! motor export [carpeta]    el juego listo para otro ordenador, con Python incluido
//! motor stubs [carpeta]     actualiza typings/motor.pyi (autocompletado)
//! motor mcp [carpeta]       servidor MCP para agentes de IA
//! motor bench               pruebas de rendimiento reproducibles
//! ```
//!
//! Hay dos ejecutables con las mismas órdenes: `motor` (de consola) y
//! `motor-ide` (de ventana: sin argumentos abre el IDE, o el juego si es un
//! juego exportado).

pub mod bench;
pub mod export;
pub mod templates;
mod zip;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use motor_ide::{IdeOptions, TemplateInfo, run_ide};
use motor_python::{PROJECT_FILE, Project, STUB, run_project, run_project_with};

use crate::export::{ExportOptions, exported_game};

const HELP: &str = "\
motor — crea, edita y ejecuta juegos escritos en Python

Uso:
  motor new <carpeta> [--plantilla <tema>]
                                  crea un proyecto nuevo. Temas: basica (por defecto),
                                  movimiento, colisiones, estados, enemigos, interfaz
                                  y guardado (cada uno con una GUIA.md y retos)
  motor ide [carpeta] [archivo]   abre el IDE: código, sprites, mapas y ejecutar
                                  (si la carpeta no existe, crea el proyecto)
  motor run [carpeta] [opciones]  ejecuta un proyecto (por defecto, la carpeta actual)
      --escena <ruta>             empieza en otra escena (\"escenas/nivel2.json\")
      --sin-recarga               no recargar al guardar archivos
      --perfil                    al cerrar, cuánto tardó cada parte (también: F3 en el juego)
  motor export [carpeta] [opciones]
                                  prepara el juego para jugarlo en otro ordenador,
                                  con Python incluido (no hay que instalar nada)
      --destino <carpeta>         dónde (por defecto, <carpeta>-exportado al lado)
      --zip                       además, un .zip para entregarlo
  motor empaquetar [carpeta] [opciones]
                                  el IDE listo para clase, con Python incluido: una
                                  carpeta para copiar a cada ordenador (por defecto, Motor-<versión>)
      --ejemplos <carpeta>        incluye los proyectos de esa carpeta como ejemplos
      --zip                       además, un .zip
  motor stubs [carpeta]           actualiza typings/motor.pyi (autocompletado de VS Code)
  motor mcp [carpeta]             servidor MCP: un agente de IA (Claude Code, Gemini CLI...)
                                  lee, cambia, ejecuta y comprueba el juego
  motor bench [escenarios] [opciones]
                                  pruebas de rendimiento reproducibles del motor
                                  (sprites, entidades, scripts, fisica; por defecto, todas)
      --segundos <n>              segundos de medida de cada una (5)
      --cantidad <n>              cuántos sprites, entidades o cuerpos
      --detalle                   el tiempo de cada parte del cuadro
      --json <archivo>            guarda los resultados
  motor --version                 muestra la versión

Mientras el juego corre, guarda un script, una imagen o una escena y el cambio
se aplica al momento. Si un script falla, el juego se detiene y muestra el
error. F5 reinicia la escena y F3 muestra el rendimiento.";

/// Archivos de la plantilla de `motor new`: (ruta, contenido).
const TEMPLATE: &[(&str, &[u8])] = &[
    (
        "proyecto.json",
        include_bytes!("../plantilla/proyecto.json"),
    ),
    (
        "escenas/principal.json",
        include_bytes!("../plantilla/escenas/principal.json"),
    ),
    (
        "prefabs/jugador.json",
        include_bytes!("../plantilla/prefabs/jugador.json"),
    ),
    (
        "prefabs/moneda.json",
        include_bytes!("../plantilla/prefabs/moneda.json"),
    ),
    (
        "imagenes/tiles.png",
        include_bytes!("../plantilla/imagenes/tiles.png"),
    ),
    (
        "imagenes/jugador.png",
        include_bytes!("../plantilla/imagenes/jugador.png"),
    ),
    (
        "imagenes/moneda.png",
        include_bytes!("../plantilla/imagenes/moneda.png"),
    ),
    (
        "scripts/jugador.py",
        include_bytes!("../plantilla/scripts/jugador.py"),
    ),
    (
        "scripts/juego.py",
        include_bytes!("../plantilla/scripts/juego.py"),
    ),
    (
        ".vscode/settings.json",
        include_bytes!("../plantilla/vscode_settings.json"),
    ),
    ("LEEME.md", include_bytes!("../plantilla/LEEME.md")),
    // Para asistentes de IA: indicaciones y el servidor MCP del motor.
    ("AGENTS.md", include_bytes!("../plantilla/AGENTS.md")),
    ("CLAUDE.md", include_bytes!("../plantilla/CLAUDE.md")),
    (".mcp.json", include_bytes!("../plantilla/mcp.json")),
    (".gitignore", include_bytes!("../plantilla/gitignore")),
    ("typings/motor.pyi", STUB.as_bytes()),
];

/// `motor` (de consola).
pub fn main_console() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match dispatch(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `motor-ide` (de ventana, sin consola): sin argumentos abre el juego
/// exportado que tenga al lado o, si no, el IDE. Los errores, al no haber
/// consola, se guardan en `motor-error.txt` junto al ejecutable.
pub fn main_window() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = if args.is_empty() && exported_game().is_none() {
        cmd_ide(&[])
    } else {
        dispatch(&args)
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::fs::write(exe.with_file_name("motor-error.txt"), format!("{e}\n"));
            }
            ExitCode::FAILURE
        }
    }
}

fn dispatch(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        // Un juego exportado: jugar.
        None if let Some(game) = exported_game() => {
            let project = Project::load(&game).map_err(|e| e.to_string())?;
            run_project(project, false).map_err(|e| e.to_string())
        }
        None | Some("help" | "-h" | "--help" | "ayuda") => {
            println!("{HELP}");
            Ok(())
        }
        Some("--version" | "-V" | "version") => {
            println!("motor {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("new" | "nuevo") => cmd_new(&args[1..]),
        Some("ide" | "editor" | "editar") => cmd_ide(&args[1..]),
        Some("run" | "ejecutar") => cmd_run(&args[1..]),
        Some("stubs") => cmd_stubs(&args[1..]),
        Some("mcp") => cmd_mcp(&args[1..]),
        Some("export" | "exportar") => cmd_export(&args[1..]),
        Some("empaquetar" | "package") => cmd_package(&args[1..]),
        Some("bench" | "medir") => cmd_bench(&args[1..]),
        // Interno: lo usa `motor mcp` para ejecutar el juego sin ventana.
        Some("__ejecutar") => motor_mcp::child_main(),
        // Interno: `motor bench` ejecuta cada escenario con ventana en otro proceso.
        Some("__bench") => bench::child_main(&args[1..]),
        Some(other) => Err(format!(
            "orden desconocida: '{other}'. Escribe `motor --help` para ver las órdenes"
        )),
    }
}

fn cmd_export(args: &[String]) -> Result<(), String> {
    let mut project = None;
    let mut dest = None;
    let mut zip = false;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--destino" | "--dest" => {
                dest = Some(PathBuf::from(
                    it.next().ok_or("--destino necesita una carpeta")?,
                ));
            }
            "--zip" => zip = true,
            flag if flag.starts_with('-') => return Err(format!("opción desconocida: {flag}")),
            path if project.is_none() => project = Some(PathBuf::from(path)),
            extra => return Err(format!("sobra el argumento '{extra}'")),
        }
    }
    let project = project.unwrap_or_else(|| PathBuf::from("."));
    if !project.join(PROJECT_FILE).is_file() {
        return Err(format!(
            "{} no es un proyecto (falta {PROJECT_FILE})",
            project.display()
        ));
    }
    let done = export::export(&ExportOptions { project, dest, zip }, &mut |line| {
        println!("{line}");
    })?;
    println!("\nListo. Para jugar: {}", done.launcher.display());
    Ok(())
}

fn cmd_package(args: &[String]) -> Result<(), String> {
    let mut dest = None;
    let mut examples = None;
    let mut zip = false;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--ejemplos" | "--examples" => {
                examples = Some(PathBuf::from(
                    it.next().ok_or("--ejemplos necesita una carpeta")?,
                ));
            }
            "--zip" => zip = true,
            flag if flag.starts_with('-') => return Err(format!("opción desconocida: {flag}")),
            path if dest.is_none() => dest = Some(PathBuf::from(path)),
            extra => return Err(format!("sobra el argumento '{extra}'")),
        }
    }
    let dest =
        dest.unwrap_or_else(|| PathBuf::from(format!("Motor-{}", env!("CARGO_PKG_VERSION"))));
    let options = export::PackageOptions {
        dest,
        examples,
        zip,
    };
    let (open, _) = export::package(&options, &mut |line| println!("{line}"))?;
    println!(
        "\nListo. Copia la carpeta (o el zip) a los ordenadores de clase y abre {}",
        open.display()
    );
    Ok(())
}

fn cmd_new(args: &[String]) -> Result<(), String> {
    let mut dir = None;
    let mut template = "basica".to_owned();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--plantilla" | "--template" => {
                template = it.next().ok_or("--plantilla necesita un tema")?.clone();
            }
            flag if flag.starts_with('-') => return Err(format!("opción desconocida: {flag}")),
            path if dir.is_none() => dir = Some(PathBuf::from(path)),
            extra => return Err(format!("sobra el argumento '{extra}'")),
        }
    }
    let Some(dir) = dir else {
        let names: Vec<&str> = templates::TEMPLATES.iter().map(|t| t.id).collect();
        return Err(format!(
            "uso: motor new <carpeta> [--plantilla <tema>]  (temas: {})",
            names.join(", ")
        ));
    };
    let chosen = templates::find(&template)?;
    create_project(&dir, chosen.id)?;
    println!("Proyecto «{}» creado en {}.\n", chosen.title, dir.display());
    if chosen.files.iter().any(|(p, _)| *p == "GUIA.md") {
        println!("Empieza por GUIA.md: explica el tema y propone retos.\n");
    }
    println!("Para editarlo y jugarlo:\n  motor ide {}\n", dir.display());
    println!("O, solo para jugarlo:\n  motor run {}", dir.display());
    Ok(())
}

/// Crea un proyecto desde una plantilla (`templates::TEMPLATES`) en una
/// carpeta nueva o vacía.
fn create_project(dir: &Path, template: &str) -> Result<(), String> {
    let template = templates::find(template)?;
    if dir.exists()
        && std::fs::read_dir(dir)
            .map(|mut d| d.next().is_some())
            .unwrap_or(true)
    {
        return Err(format!(
            "{} ya existe y no está vacía: elige otro nombre",
            dir.display()
        ));
    }
    let title = std::path::absolute(dir)
        .ok()
        .and_then(|d| {
            d.file_name()
                .map(|n| n.to_string_lossy().replace(['_', '-'], " "))
        })
        .unwrap_or_else(|| "Mi juego".to_owned());

    if template.id == "vacio" {
        for sub in ["escenas", "prefabs", "imagenes", "scripts", "sonidos"] {
            std::fs::create_dir_all(dir.join(sub))
                .map_err(|e| format!("no se pudo crear {sub}: {e}"))?;
        }
        let blank_project = format!(
            "{{\n  \"titulo\": \"{title}\",\n  \"ventana\": [1280, 720],\n  \"escena\": \"escenas/principal.json\",\n  \"camara\": {{ \"alto\": 180 }},\n  \"pixel_art\": true,\n  \"gravedad\": [0, 0],\n  \"fondo\": \"#101624\"\n}}\n"
        );
        let blank_scene = "{\n  \"nombre\": \"Escena principal\",\n  \"fondo\": \"#101624\",\n  \"entidades\": []\n}\n";
        let files: &[(&str, &[u8])] = &[
            ("proyecto.json", blank_project.as_bytes()),
            ("escenas/principal.json", blank_scene.as_bytes()),
            (
                ".vscode/settings.json",
                include_bytes!("../plantilla/vscode_settings.json"),
            ),
            (".mcp.json", include_bytes!("../plantilla/mcp.json")),
            (".gitignore", include_bytes!("../plantilla/gitignore")),
            ("typings/motor.pyi", STUB.as_bytes()),
        ];
        for (path, content) in files {
            let full = dir.join(path);
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("no se pudo crear {}: {e}", parent.display()))?;
            }
            std::fs::write(&full, content)
                .map_err(|e| format!("no se pudo escribir {}: {e}", full.display()))?;
        }
        return Ok(());
    }

    // La básica y, encima, los archivos del tema (que pueden sustituir a los de la básica).
    let files = TEMPLATE
        .iter()
        .filter(|(p, _)| !template.files.iter().any(|(q, _)| q == p))
        .chain(template.files.iter());
    for (path, content) in files {
        let full = dir.join(path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("no se pudo crear {}: {e}", parent.display()))?;
        }
        // Los archivos de texto llevan el título; las imágenes se copian tal cual.
        let content: Vec<u8> = match std::str::from_utf8(content) {
            Ok(text) if !path.ends_with(".png") => text.replace("{{titulo}}", &title).into_bytes(),
            _ => content.to_vec(),
        };
        std::fs::write(&full, content)
            .map_err(|e| format!("no se pudo escribir {}: {e}", full.display()))?;
    }
    Ok(())
}

fn cmd_ide(args: &[String]) -> Result<(), String> {
    let open = args.get(1).cloned();
    if args.len() > 2 {
        return Err("uso: motor ide [carpeta] [archivo]".to_owned());
    }
    let project = match args.first() {
        Some(dir) => Some(prepare_ide_project(PathBuf::from(dir))?),
        // Sin carpeta: el proyecto de aquí, o la pantalla de bienvenida.
        None if Path::new(PROJECT_FILE).is_file() => Some(PathBuf::from(".")),
        None => None,
    };
    if let Some(dir) = &project {
        refresh_stub(dir);
    }
    let motor_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let checker: motor_ide::SyntaxChecker = Arc::new(|text: &str, rel: &str| {
        motor_python::check_syntax(text, rel)
            .map(|issue| issue.map(|i| (i.line, i.column, i.message)))
    });
    run_ide(IdeOptions {
        project,
        open,
        motor_exe,
        api_stub: STUB.to_owned(),
        syntax_checker: Some(checker),
        create_project: Some(Arc::new(|dir: &Path, template: &str| {
            create_project(dir, template)
        })),
        templates: templates::TEMPLATES
            .iter()
            .map(|t| TemplateInfo {
                id: t.id.to_owned(),
                title: t.title.to_owned(),
                summary: t.summary.to_owned(),
            })
            .collect(),
        examples: bundled_examples(),
        config_path: None,
    })
}

/// Los proyectos de `ejemplos/` del paquete para clase (`motor empaquetar`):
/// junto al ejecutable o, en Linux, una carpeta más arriba (`bin/`).
fn bundled_examples() -> Vec<PathBuf> {
    let Ok(exe) = std::env::current_exe() else {
        return Vec::new();
    };
    let Some(dir) = exe.parent() else {
        return Vec::new();
    };
    let Some(examples) = [Some(dir), dir.parent()]
        .into_iter()
        .flatten()
        .find(|d| d.join(export::PACKAGE_MARKER).is_file())
        .map(|d| d.join("ejemplos"))
    else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = std::fs::read_dir(examples)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.join(PROJECT_FILE).is_file())
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found
}

/// La carpeta que se pasó a `motor ide`: si está vacía o no existe, crea ahí
/// un proyecto nuevo.
fn prepare_ide_project(dir: PathBuf) -> Result<PathBuf, String> {
    if !dir.join(PROJECT_FILE).is_file() {
        let empty = !dir.exists()
            || std::fs::read_dir(&dir)
                .map(|mut d| d.next().is_none())
                .unwrap_or(false);
        if !empty {
            return Err(format!(
                "{} no es un proyecto (falta {PROJECT_FILE}). Usa una carpeta nueva para crear uno",
                dir.display()
            ));
        }
        create_project(&dir, "vacio")?;
        println!("Proyecto en blanco creado en {}", dir.display());
    }
    Ok(dir)
}

fn cmd_bench(args: &[String]) -> Result<(), String> {
    let mut options = bench::BenchOptions::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--segundos" | "--seconds" => {
                let value = it.next().ok_or("--segundos necesita un número")?;
                options.seconds = value
                    .parse()
                    .map_err(|_| format!("--segundos: «{value}» no es un número"))?;
            }
            "--cantidad" | "--count" => {
                let value = it.next().ok_or("--cantidad necesita un número")?;
                options.count = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--cantidad: «{value}» no es un número entero"))?,
                );
            }
            "--json" => {
                options.json = Some(PathBuf::from(it.next().ok_or("--json necesita una ruta")?));
            }
            "--detalle" | "--detail" => options.detail = true,
            flag if flag.starts_with('-') => return Err(format!("opción desconocida: {flag}")),
            scenario => options.scenarios.push(scenario.to_owned()),
        }
    }
    bench::run(&options).map(|_| ())
}

fn cmd_run(args: &[String]) -> Result<(), String> {
    let mut dir = None;
    let mut scene = None;
    let mut hot_reload = true;
    let mut profile = false;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--escena" | "--scene" => {
                scene = Some(it.next().ok_or("--escena necesita una ruta")?.clone());
            }
            "--sin-recarga" | "--no-reload" => hot_reload = false,
            "--perfil" | "--profile" => profile = true,
            flag if flag.starts_with('-') => return Err(format!("opción desconocida: {flag}")),
            path if dir.is_none() => dir = Some(PathBuf::from(path)),
            extra => return Err(format!("sobra el argumento '{extra}'")),
        }
    }
    let dir = dir.unwrap_or_else(|| PathBuf::from("."));
    let mut project = Project::load(&dir).map_err(|e| e.to_string())?;
    if let Some(s) = scene {
        project.scene = s;
    }
    refresh_stub(&project.root);
    let config = project.app_config(hot_reload).with_profile(profile);
    run_project_with(project, config).map_err(|e| e.to_string())
}

fn cmd_mcp(args: &[String]) -> Result<(), String> {
    if args.len() > 1 {
        return Err("uso: motor mcp [carpeta]".to_owned());
    }
    let root = args
        .first()
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    if !root.join(PROJECT_FILE).is_file() {
        return Err(format!(
            "{} no es un proyecto (falta {PROJECT_FILE}). Crea uno con `motor new`",
            root.display()
        ));
    }
    // Nada de println!: la salida estándar es el canal de MCP.
    let stub = root.join("typings").join("motor.pyi");
    if std::fs::read_to_string(&stub).is_ok_and(|old| old != STUB) {
        let _ = std::fs::write(&stub, STUB);
    }
    motor_mcp::serve(motor_mcp::Options {
        root,
        motor_exe: std::env::current_exe().map_err(|e| e.to_string())?,
    })
}

fn cmd_stubs(args: &[String]) -> Result<(), String> {
    let dir = args
        .first()
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    if !dir.join(PROJECT_FILE).is_file() {
        return Err(format!(
            "{} no es un proyecto (falta {PROJECT_FILE})",
            dir.display()
        ));
    }
    let path = dir.join("typings").join("motor.pyi");
    std::fs::create_dir_all(path.parent().unwrap_or(&dir)).map_err(|e| e.to_string())?;
    std::fs::write(&path, STUB).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("actualizado {}", path.display());
    Ok(())
}

/// Si el proyecto tiene `typings/motor.pyi` de otra versión del motor, lo actualiza.
fn refresh_stub(root: &Path) {
    let path = root.join("typings").join("motor.pyi");
    if let Ok(old) = std::fs::read_to_string(&path)
        && old != STUB
        && std::fs::write(&path, STUB).is_ok()
    {
        println!("typings/motor.pyi actualizado a esta versión del motor");
    }
}
