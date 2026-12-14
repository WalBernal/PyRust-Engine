//! `motor export`: el juego listo para jugar en otro ordenador, **con Python
//! incluido** (no hace falta instalar nada).
//!
//! En Windows queda así:
//!
//! ```text
//! Mi juego/
//!   Mi juego.exe          el motor (sin ventana de consola)
//!   python313.dll ...     Python y lo que necesita
//!   python313._pth        dice a Python que use solo lo de esta carpeta
//!   python/               biblioteca estándar (python313.zip) y módulos nativos
//!   juego/                el proyecto: escenas, scripts, imágenes, sonidos
//!   LEEME.txt
//! ```
//!
//! En Linux el ejecutable va en `bin/`, Python en `lib/` y `python/`, y
//! `Mi juego.sh` lo arranca con las variables de entorno adecuadas.

use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use motor_python::{PROJECT_FILE, Project, python_runtime};

use crate::zip::ZipWriter;

/// Carpeta del juego exportado (junto al ejecutable).
pub const GAME_DIR: &str = "juego";
/// Archivo que marca una carpeta como exportada por Motor (así se puede
/// reemplazar sin miedo a borrar otra cosa, y el ejecutable sabe que es un juego).
pub const MARKER: &str = ".exportado-con-motor";

/// Qué exportar y adónde.
pub struct ExportOptions {
    /// Carpeta del proyecto.
    pub project: PathBuf,
    /// Carpeta de destino (por defecto, `<proyecto>-exportado` al lado).
    pub dest: Option<PathBuf>,
    /// Crear también un `.zip` para entregarlo.
    pub zip: bool,
}

/// Resultado de la exportación.
pub struct Exported {
    /// Carpeta con el juego.
    pub folder: PathBuf,
    /// Lo que hay que abrir para jugar.
    pub launcher: PathBuf,
    /// El `.zip`, si se pidió.
    pub zip: Option<PathBuf>,
}

/// Carpetas y archivos del proyecto que no viajan con el juego.
fn skip_in_project(name: &str) -> bool {
    name.starts_with('.')
        || matches!(
            name,
            "typings" | "__pycache__" | "partidas" | "AGENTS.md" | "CLAUDE.md"
        )
        || name.ends_with("-exportado")
        || name.ends_with(".pyc")
}

/// Partes de la biblioteca estándar de Python que un juego no usa.
fn skip_in_stdlib(name: &str) -> bool {
    matches!(
        name,
        "test"
            | "tests"
            | "idle_test"
            | "idlelib"
            | "tkinter"
            | "turtledemo"
            | "ensurepip"
            | "site-packages"
            | "dist-packages"
            | "venv"
            | "__pycache__"
            | "lib2to3"
            | "pydoc_data"
    ) || name.starts_with("config-")
        || name.starts_with("_test")
        || name.starts_with("xxlimited")
        || name.starts_with("_tkinter")
        || name.starts_with("tcl")
        || name.starts_with("tk")
        || name.ends_with(".ico")
        || name.ends_with(".pyc")
}

/// Nombre de archivo a partir del título del juego.
pub fn file_name_for(title: &str) -> String {
    let clean: String = title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '(' | ')') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let clean = clean.trim().to_owned();
    if !clean.chars().any(char::is_alphanumeric) {
        "juego".to_owned()
    } else {
        clean
    }
}

fn io_err(path: &Path, e: std::io::Error) -> String {
    format!("{}: {e}", path.display())
}

/// Copia una carpeta entera (sin lo que `skip` descarte). Devuelve los bytes.
fn copy_tree(from: &Path, to: &Path, skip: &dyn Fn(&str) -> bool) -> Result<u64, String> {
    fs::create_dir_all(to).map_err(|e| io_err(to, e))?;
    let mut total = 0;
    for entry in fs::read_dir(from).map_err(|e| io_err(from, e))? {
        let entry = entry.map_err(|e| io_err(from, e))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if skip(&name) {
            continue;
        }
        let path = entry.path();
        let target = to.join(&name);
        if path.is_dir() {
            total += copy_tree(&path, &target, skip)?;
        } else if path.is_file() {
            total += fs::copy(&path, &target).map_err(|e| io_err(&path, e))?;
        }
    }
    Ok(total)
}

/// Todos los archivos de una carpeta: (ruta relativa con `/`, ruta completa).
fn walk(root: &Path, skip: &dyn Fn(&str) -> bool) -> Result<Vec<(String, PathBuf)>, String> {
    fn go(
        dir: &Path,
        prefix: &str,
        skip: &dyn Fn(&str) -> bool,
        out: &mut Vec<(String, PathBuf)>,
    ) -> Result<(), String> {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .map_err(|e| io_err(dir, e))?
            .filter_map(Result::ok)
            .collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            if skip(&name) {
                continue;
            }
            let path = entry.path();
            let rel = format!("{prefix}{name}");
            if path.is_dir() {
                go(&path, &format!("{rel}/"), skip, out)?;
            } else if path.is_file() {
                out.push((rel, path));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    go(root, "", skip, &mut out)?;
    Ok(out)
}

fn copy_file(from: &Path, to_dir: &Path) -> Result<u64, String> {
    let name = from
        .file_name()
        .ok_or_else(|| format!("{} no es un archivo", from.display()))?;
    fs::copy(from, to_dir.join(name)).map_err(|e| io_err(from, e))
}

fn mb(bytes: u64) -> String {
    if bytes < 1_048_576 {
        format!("{} KB", bytes.div_ceil(1024))
    } else {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    }
}

/// Copia a `dest` el Python que usa este proceso, de forma que un ejecutable
/// en `dest` (Windows) o en `dest/bin` (Linux, con `Mi juego.sh`) lo use sin
/// depender de nada instalado.
pub fn bundle_python(dest: &Path, log: &mut dyn FnMut(String)) -> Result<(), String> {
    let rt = python_runtime().map_err(|e| format!("no se pudo consultar Python: {e}"))?;
    let (major, minor) = rt.version;
    log(format!(
        "Python {major}.{minor}: {}",
        if rt.library.as_os_str().is_empty() {
            rt.prefix.display().to_string()
        } else {
            rt.library.display().to_string()
        }
    ));
    if cfg!(windows) {
        bundle_python_windows(dest, &rt, major, minor, log)
    } else {
        bundle_python_unix(dest, &rt, major, minor, log)
    }
}

fn bundle_python_windows(
    dest: &Path,
    rt: &motor_python::PythonRuntime,
    major: u32,
    minor: u32,
    log: &mut dyn FnMut(String),
) -> Result<(), String> {
    let lib_dir = rt
        .library
        .parent()
        .ok_or("no se sabe dónde está la DLL de Python")?
        .to_path_buf();
    let pth_name = format!("python{major}{minor}._pth");
    let mut total = 0;
    for name in [
        format!("python{major}{minor}.dll"),
        "python3.dll".to_owned(),
        "vcruntime140.dll".to_owned(),
        "vcruntime140_1.dll".to_owned(),
    ] {
        let path = lib_dir.join(&name);
        if path.is_file() {
            total += copy_file(&path, dest)?;
        }
    }
    let python_dir = dest.join("python");
    if lib_dir.join(&pth_name).is_file() && lib_dir.join("python").is_dir() {
        // Este motor ya es una copia con Python incluido (el IDE de los alumnos):
        // se copia igual.
        total += copy_file(&lib_dir.join(&pth_name), dest)?;
        total += copy_tree(&lib_dir.join("python"), &python_dir, &|_| false)?;
    } else {
        // Python instalado: módulos nativos de DLLs/ y la biblioteca estándar en un zip.
        fs::create_dir_all(&python_dir).map_err(|e| io_err(&python_dir, e))?;
        let dlls = rt.prefix.join("DLLs");
        if dlls.is_dir() {
            total += copy_tree(&dlls, &python_dir, &skip_in_stdlib)?;
        }
        let stdlib = if rt.stdlib.is_dir() {
            rt.stdlib.clone()
        } else {
            rt.prefix.join("Lib")
        };
        if !stdlib.join("os.py").is_file() {
            return Err(format!(
                "no encuentro la biblioteca estándar de Python en {}",
                stdlib.display()
            ));
        }
        let zip_path = python_dir.join(format!("python{major}{minor}.zip"));
        let file = File::create(&zip_path).map_err(|e| io_err(&zip_path, e))?;
        let mut zip = ZipWriter::new(BufWriter::new(file));
        for (rel, path) in walk(&stdlib, &skip_in_stdlib)? {
            let data = fs::read(&path).map_err(|e| io_err(&path, e))?;
            zip.add(&rel, &data, false)
                .map_err(|e| io_err(&zip_path, e))?;
        }
        zip.finish().map_err(|e| io_err(&zip_path, e))?;
        total += fs::metadata(&zip_path).map_or(0, |m| m.len());
        let pth = format!("python\\python{major}{minor}.zip\npython\n");
        fs::write(dest.join(&pth_name), pth).map_err(|e| io_err(dest, e))?;
    }
    log(format!("Python incluido ({})", mb(total)));
    Ok(())
}

fn bundle_python_unix(
    dest: &Path,
    rt: &motor_python::PythonRuntime,
    major: u32,
    minor: u32,
    log: &mut dyn FnMut(String),
) -> Result<(), String> {
    let mut total = 0;
    if !rt.library.as_os_str().is_empty() {
        let lib = dest.join("lib");
        fs::create_dir_all(&lib).map_err(|e| io_err(&lib, e))?;
        total += copy_file(&rt.library, &lib)?;
    }
    if !rt.stdlib.join("os.py").is_file() {
        return Err(format!(
            "no encuentro la biblioteca estándar de Python en {}",
            rt.stdlib.display()
        ));
    }
    let target = dest
        .join("python")
        .join("lib")
        .join(format!("python{major}.{minor}"));
    total += copy_tree(&rt.stdlib, &target, &skip_in_stdlib)?;
    log(format!("Python incluido ({})", mb(total)));
    Ok(())
}

/// El ejecutable que se copia: `motor-ide` (sin consola) si está al lado.
fn window_exe() -> Result<PathBuf, String> {
    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    let window = current.with_file_name(format!("motor-ide{}", std::env::consts::EXE_SUFFIX));
    Ok(if window.is_file() { window } else { current })
}

/// Prepara la carpeta de destino: nueva, vacía o hecha antes por esta misma
/// orden (la que tiene el archivo `marker`).
fn prepare_dest(dest: &Path, marker: &str) -> Result<(), String> {
    if dest.exists() {
        let empty = fs::read_dir(dest)
            .map(|mut d| d.next().is_none())
            .unwrap_or(false);
        if !empty && !dest.join(marker).is_file() {
            return Err(format!(
                "{} ya existe y no la hizo el motor: elige otra carpeta",
                dest.display()
            ));
        }
        fs::remove_dir_all(dest).map_err(|e| {
            format!(
                "no se pudo vaciar {} (¿está el juego abierto?): {e}",
                dest.display()
            )
        })?;
    }
    fs::create_dir_all(dest).map_err(|e| io_err(dest, e))
}

/// Exporta el juego. `log` recibe lo que va pasando.
pub fn export(opts: &ExportOptions, log: &mut dyn FnMut(String)) -> Result<Exported, String> {
    let project = Project::load(&opts.project).map_err(|e| e.to_string())?;
    let root = std::path::absolute(&opts.project).map_err(|e| e.to_string())?;
    let dir_name = root
        .file_name()
        .map_or_else(|| "juego".to_owned(), |n| n.to_string_lossy().into_owned());
    let dest = match &opts.dest {
        Some(d) => std::path::absolute(d).map_err(|e| e.to_string())?,
        None => root.with_file_name(format!("{dir_name}-exportado")),
    };
    if dest.starts_with(&root) {
        return Err("la carpeta de destino no puede estar dentro del proyecto".to_owned());
    }
    if cfg!(debug_assertions) {
        log(
            "Aviso: este motor está compilado en modo depuración; el juego irá más lento. \
             Para exportar, mejor instala el motor con `cargo install --path crates/motor_cli`."
                .to_owned(),
        );
    }
    let title = file_name_for(&project.title);
    log(format!(
        "Exportando «{}» a {}",
        project.title,
        dest.display()
    ));
    prepare_dest(&dest, MARKER)?;

    let bytes = copy_tree(&root, &dest.join(GAME_DIR), &skip_in_project)?;
    log(format!("Juego copiado ({})", mb(bytes)));

    bundle_python(&dest, log)?;

    let exe = window_exe()?;
    let launcher = if cfg!(windows) {
        let target = dest.join(format!("{title}.exe"));
        fs::copy(&exe, &target).map_err(|e| io_err(&exe, e))?;
        target
    } else {
        let bin = dest.join("bin");
        fs::create_dir_all(&bin).map_err(|e| io_err(&bin, e))?;
        let target = bin.join("motor-juego");
        fs::copy(&exe, &target).map_err(|e| io_err(&exe, e))?;
        let script = format!(
            "#!/bin/sh\n\
             # «{}», exportado con Motor: usa el Python de esta carpeta.\n\
             DIR=\"$(cd \"$(dirname \"$0\")\" && pwd)\"\n\
             export LD_LIBRARY_PATH=\"$DIR/lib${{LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}}\"\n\
             export PYTHONHOME=\"$DIR/python\"\n\
             exec \"$DIR/bin/motor-juego\" \"$@\"\n",
            project.title
        );
        let launcher = dest.join(format!("{title}.sh"));
        fs::write(&launcher, script).map_err(|e| io_err(&launcher, e))?;
        set_executable(&launcher)?;
        set_executable(&target)?;
        launcher
    };
    log(format!(
        "Ejecutable: {}",
        launcher.file_name().unwrap_or_default().to_string_lossy()
    ));

    let how = if cfg!(windows) {
        format!("Para jugar, abre «{title}.exe» (doble clic).")
    } else {
        format!("Para jugar, ejecuta «{title}.sh».")
    };
    let readme = format!(
        "{}\r\n\r\n{how}\r\n\r\nNo hace falta instalar nada: Python va incluido en esta carpeta.\r\n\
         El código y los recursos del juego están en la carpeta «{GAME_DIR}».\r\n\r\n\
         Hecho con Motor.\r\n",
        project.title
    );
    fs::write(dest.join("LEEME.txt"), readme).map_err(|e| io_err(&dest, e))?;
    fs::write(dest.join(MARKER), PROJECT_FILE).map_err(|e| io_err(&dest, e))?;

    let zip = if opts.zip {
        let path = dest.with_file_name(format!(
            "{}.zip",
            dest.file_name().unwrap_or_default().to_string_lossy()
        ));
        write_zip(&dest, &path)?;
        log(format!(
            "Zip para entregar: {} ({})",
            path.display(),
            mb(fs::metadata(&path).map_or(0, |m| m.len()))
        ));
        Some(path)
    } else {
        None
    };
    Ok(Exported {
        folder: dest,
        launcher,
        zip,
    })
}

/// Archivo que marca una carpeta hecha por `motor empaquetar`.
pub const PACKAGE_MARKER: &str = ".paquete-de-motor";

/// Qué empaquetar con [`package`].
pub struct PackageOptions {
    /// Dónde (se crea; si ya existe, tiene que ser un paquete anterior o estar vacía).
    pub dest: PathBuf,
    /// Proyectos de ejemplo para incluir: las subcarpetas de esta carpeta que
    /// tengan `proyecto.json`.
    pub examples: Option<PathBuf>,
    /// Además, un `.zip` al lado.
    pub zip: bool,
}

/// El IDE listo para los alumnos: el motor, el IDE y Python en una carpeta
/// que no necesita instalar nada. Devuelve el programa que hay que abrir y el zip.
pub fn package(
    opts: &PackageOptions,
    log: &mut dyn FnMut(String),
) -> Result<(PathBuf, Option<PathBuf>), String> {
    let dest = std::path::absolute(&opts.dest).map_err(|e| e.to_string())?;
    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe =
        |name: &str| current.with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    let (console, window) = (exe("motor"), exe("motor-ide"));
    for program in [&console, &window] {
        if !program.is_file() {
            return Err(format!(
                "falta {}: compila los dos programas con `cargo build --release -p motor_cli`",
                program.display()
            ));
        }
    }
    if cfg!(debug_assertions) {
        log(
            "Aviso: este motor está compilado en modo depuración; para los alumnos, \
             mejor `cargo build --release -p motor_cli` y empaqueta con target/release/motor."
                .to_owned(),
        );
    }
    log(format!(
        "Empaquetando Motor {} en {}",
        env!("CARGO_PKG_VERSION"),
        dest.display()
    ));
    prepare_dest(&dest, PACKAGE_MARKER)?;

    bundle_python(&dest, log)?;

    let open = if cfg!(windows) {
        // «Motor IDE.exe» (sin consola) y «motor.exe» (para la terminal y los agentes de IA).
        let ide = dest.join("Motor IDE.exe");
        fs::copy(&window, &ide).map_err(|e| io_err(&window, e))?;
        fs::copy(&console, dest.join("motor.exe")).map_err(|e| io_err(&console, e))?;
        ide
    } else {
        let bin = dest.join("bin");
        fs::create_dir_all(&bin).map_err(|e| io_err(&bin, e))?;
        for (from, name) in [(&console, "motor"), (&window, "motor-ide")] {
            let target = bin.join(name);
            fs::copy(from, &target).map_err(|e| io_err(from, e))?;
            set_executable(&target)?;
        }
        let mut open = PathBuf::new();
        for (script, program) in [("Motor.sh", "motor-ide"), ("motor.sh", "motor")] {
            let text = format!(
                "#!/bin/sh\n\
                 # Motor con su propio Python (el de esta carpeta).\n\
                 DIR=\"$(cd \"$(dirname \"$0\")\" && pwd)\"\n\
                 export LD_LIBRARY_PATH=\"$DIR/lib${{LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}}\"\n\
                 export PYTHONHOME=\"$DIR/python\"\n\
                 exec \"$DIR/bin/{program}\" \"$@\"\n"
            );
            let path = dest.join(script);
            fs::write(&path, text).map_err(|e| io_err(&path, e))?;
            set_executable(&path)?;
            if program == "motor-ide" {
                open = path;
            }
        }
        open
    };
    log(format!(
        "Programas copiados: {}",
        open.file_name().unwrap_or_default().to_string_lossy()
    ));

    if let Some(examples) = &opts.examples {
        let mut names = Vec::new();
        let entries = fs::read_dir(examples).map_err(|e| io_err(examples, e))?;
        let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        dirs.sort();
        for dir in dirs.iter().filter(|d| d.join(PROJECT_FILE).is_file()) {
            let name = dir
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            copy_tree(dir, &dest.join("ejemplos").join(&name), &skip_in_project)?;
            names.push(name);
        }
        if names.is_empty() {
            log(format!(
                "No hay proyectos de ejemplo en {}",
                examples.display()
            ));
        } else {
            log(format!("Ejemplos: {}", names.join(", ")));
        }
    }

    let (open_how, cli) = if cfg!(windows) {
        ("abre «Motor IDE.exe» (doble clic)", "motor.exe")
    } else {
        ("ejecuta «Motor.sh»", "motor.sh")
    };
    let readme = format!(
        "Motor {version}\r\n\r\n\
         Para empezar, {open_how}. No hace falta instalar nada: Python va incluido.\r\n\r\n\
         - «Nuevo juego» crea un proyecto desde una plantilla. Las plantillas por tema\r\n\
         \x20 (movimiento, colisiones, estados, enemigos, interfaz, guardado) traen una\r\n\
         \x20 GUIA.md con explicaciones y retos.\r\n\
         - F5 ejecuta el juego; «Exportar» lo prepara para jugarlo en otro ordenador.\r\n\
         - La carpeta «ejemplos», si está, tiene juegos para abrir y estudiar.\r\n\r\n\
         Desde la terminal: {cli} --help\r\n",
        version = env!("CARGO_PKG_VERSION"),
    );
    fs::write(dest.join("LEEME.txt"), readme).map_err(|e| io_err(&dest, e))?;
    fs::write(dest.join(PACKAGE_MARKER), env!("CARGO_PKG_VERSION"))
        .map_err(|e| io_err(&dest, e))?;

    let zip = if opts.zip {
        let path = dest.with_file_name(format!(
            "{}.zip",
            dest.file_name().unwrap_or_default().to_string_lossy()
        ));
        write_zip(&dest, &path)?;
        log(format!(
            "Zip: {} ({})",
            path.display(),
            mb(fs::metadata(&path).map_or(0, |m| m.len()))
        ));
        Some(path)
    } else {
        None
    };
    Ok((open, zip))
}

/// Comprime una carpeta (dentro del zip, en una carpeta con su nombre).
fn write_zip(folder: &Path, path: &Path) -> Result<(), String> {
    let top = folder
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let file = File::create(path).map_err(|e| io_err(path, e))?;
    let mut zip = ZipWriter::new(BufWriter::new(file));
    for (rel, full) in walk(folder, &|_| false)? {
        let data = fs::read(&full).map_err(|e| io_err(&full, e))?;
        let executable = rel.ends_with(".sh") || rel.starts_with("bin/");
        zip.add(&format!("{top}/{rel}"), &data, executable)
            .map_err(|e| io_err(path, e))?;
    }
    zip.finish().map_err(|e| io_err(path, e))?;
    Ok(())
}

#[cfg(unix)]
fn set_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).map_err(|e| io_err(path, e))
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) -> Result<(), String> {
    Ok(())
}

/// Si este ejecutable es un juego exportado, la carpeta del juego.
pub fn exported_game() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    // Windows: el .exe junto a `juego/`. Linux: `bin/motor-juego`.
    [Some(dir), dir.parent()]
        .into_iter()
        .flatten()
        .find(|d| d.join(MARKER).is_file() && d.join(GAME_DIR).join(PROJECT_FILE).is_file())
        .map(|d| d.join(GAME_DIR))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nombres_de_archivo() {
        assert_eq!(file_name_for("Mi juego"), "Mi juego");
        assert_eq!(file_name_for("¿Pong: 2?"), "_Pong_ 2_");
        assert_eq!(file_name_for("  ...  "), "juego");
        assert_eq!(file_name_for("Ñandú"), "Ñandú");
    }

    #[test]
    fn que_se_copia() {
        for name in [
            ".motor",
            ".vscode",
            "typings",
            "__pycache__",
            "AGENTS.md",
            "x.pyc",
        ] {
            assert!(skip_in_project(name), "{name}");
        }
        for name in ["scripts", "imagenes", "LEEME.md", "proyecto.json", "datos"] {
            assert!(!skip_in_project(name), "{name}");
        }
        for name in [
            "test",
            "idlelib",
            "tkinter",
            "_testcapi.pyd",
            "tk86t.dll",
            "py.ico",
        ] {
            assert!(skip_in_stdlib(name), "{name}");
        }
        for name in [
            "json",
            "random.py",
            "_ctypes.pyd",
            "libffi-8.dll",
            "encodings",
        ] {
            assert!(!skip_in_stdlib(name), "{name}");
        }
    }
}
