//! `motor`: crea y ejecuta juegos escritos en Python.
//!
//! ```text
//! motor new mi_juego        crea un proyecto nuevo desde la plantilla
//! motor run [carpeta]       ejecuta un proyecto (con recarga en caliente)
//! motor stubs [carpeta]     actualiza typings/motor.pyi (autocompletado)
//! ```

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use motor_python::{PROJECT_FILE, Project, STUB, run_project};

const HELP: &str = "\
motor — crea y ejecuta juegos escritos en Python

Uso:
  motor new <carpeta>             crea un proyecto nuevo desde la plantilla
  motor run [carpeta] [opciones]  ejecuta un proyecto (por defecto, la carpeta actual)
      --escena <ruta>             empieza en otra escena (\"escenas/nivel2.json\")
      --sin-recarga               no recargar al guardar archivos
  motor stubs [carpeta]           actualiza typings/motor.pyi (autocompletado de VS Code)
  motor --version                 muestra la versión

Mientras el juego corre, guarda un script o una escena y el cambio se aplica al
momento. Si un script falla, el juego se detiene y muestra el error. F5 reinicia
la escena.";

/// Archivos de la plantilla de `motor new`: (ruta, contenido).
const TEMPLATE: &[(&str, &str)] = &[
    ("proyecto.json", include_str!("../plantilla/proyecto.json")),
    (
        "escenas/principal.json",
        include_str!("../plantilla/escenas/principal.json"),
    ),
    (
        "prefabs/moneda.json",
        include_str!("../plantilla/prefabs/moneda.json"),
    ),
    (
        "prefabs/pared.json",
        include_str!("../plantilla/prefabs/pared.json"),
    ),
    (
        "scripts/jugador.py",
        include_str!("../plantilla/scripts/jugador.py"),
    ),
    (
        "scripts/juego.py",
        include_str!("../plantilla/scripts/juego.py"),
    ),
    (
        ".vscode/settings.json",
        include_str!("../plantilla/vscode_settings.json"),
    ),
    ("LEEME.md", include_str!("../plantilla/LEEME.md")),
    ("typings/motor.pyi", STUB),
];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        None | Some("help" | "-h" | "--help" | "ayuda") => {
            println!("{HELP}");
            Ok(())
        }
        Some("--version" | "-V" | "version") => {
            println!("motor {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("new" | "nuevo") => cmd_new(&args[1..]),
        Some("run" | "ejecutar") => cmd_run(&args[1..]),
        Some("stubs") => cmd_stubs(&args[1..]),
        Some(other) => Err(format!(
            "orden desconocida: '{other}'. Escribe `motor --help` para ver las órdenes"
        )),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn cmd_new(args: &[String]) -> Result<(), String> {
    let [dir] = args else {
        return Err("uso: motor new <carpeta>".to_owned());
    };
    let dir = PathBuf::from(dir);
    if dir.exists()
        && std::fs::read_dir(&dir)
            .map(|mut d| d.next().is_some())
            .unwrap_or(true)
    {
        return Err(format!(
            "{} ya existe y no está vacía: elige otro nombre",
            dir.display()
        ));
    }
    let title = dir
        .file_name()
        .map(|n| n.to_string_lossy().replace(['_', '-'], " "))
        .unwrap_or_else(|| "Mi juego".to_owned());
    for (path, content) in TEMPLATE {
        let full = dir.join(path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("no se pudo crear {}: {e}", parent.display()))?;
        }
        let content = content.replace("{{titulo}}", &title);
        std::fs::write(&full, content)
            .map_err(|e| format!("no se pudo escribir {}: {e}", full.display()))?;
    }
    println!("Proyecto creado en {}.\n", dir.display());
    println!("Para jugarlo:\n  cd {}\n  motor run\n", dir.display());
    println!("Abre la carpeta con VS Code y edita scripts/jugador.py con el juego en marcha.");
    Ok(())
}

fn cmd_run(args: &[String]) -> Result<(), String> {
    let mut dir = None;
    let mut scene = None;
    let mut hot_reload = true;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--escena" | "--scene" => {
                scene = Some(it.next().ok_or("--escena necesita una ruta")?.clone());
            }
            "--sin-recarga" | "--no-reload" => hot_reload = false,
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
    run_project(project, hot_reload).map_err(|e| e.to_string())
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
