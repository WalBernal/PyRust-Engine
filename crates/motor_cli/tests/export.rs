//! `motor export`: el juego exportado funciona con el Python de su carpeta.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

const MOTOR: &str = env!("CARGO_BIN_EXE_motor");

#[test]
fn el_juego_exportado_usa_su_propio_python() {
    let dir = std::env::temp_dir()
        .join("motor_cli_pruebas")
        .join(format!("export-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let project = dir.join("Mi_juego");
    assert!(
        Command::new(MOTOR)
            .arg("new")
            .arg(&project)
            .stdout(Stdio::null())
            .status()
            .unwrap()
            .success()
    );
    let script = project.join("scripts").join("juego.py");
    let mut code = std::fs::read_to_string(&script).unwrap();
    code.push_str("\nimport sys, json, random, collections\nprint('prefijo', sys.prefix)\n");
    std::fs::write(&script, code).unwrap();

    let out = Command::new(MOTOR)
        .arg("export")
        .arg(&project)
        .arg("--zip")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let folder = dir.join("Mi_juego-exportado");
    assert!(folder.join("juego").join("proyecto.json").is_file());
    assert!(!folder.join("juego").join("typings").exists());
    assert!(!folder.join("juego").join("AGENTS.md").exists());
    assert!(dir.join("Mi_juego-exportado.zip").is_file());

    // Lo que se abre para jugar (aquí, sin ventana: la orden interna de `motor mcp`).
    let launcher = if cfg!(windows) {
        folder.join("Mi juego.exe")
    } else {
        folder.join("Mi juego.sh")
    };
    assert!(launcher.is_file(), "{text}");
    let report = run_headless(&launcher, &folder.join("juego"));
    assert!(report.contains("\"ok\":true"), "{report}");
    let folder_text = folder.to_string_lossy().replace('\\', "\\\\");
    assert!(
        report.contains(&format!("prefijo {folder_text}")),
        "{report}"
    );

    // Exportar otra vez reemplaza la anterior; una carpeta ajena no se toca.
    let again = Command::new(MOTOR)
        .arg("export")
        .arg(&project)
        .output()
        .unwrap();
    assert!(again.status.success());
    let other = dir.join("otra");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("importante.txt"), "no borrar").unwrap();
    let refused = Command::new(MOTOR)
        .arg("export")
        .arg(&project)
        .arg("--destino")
        .arg(&other)
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert!(other.join("importante.txt").is_file());
    let _ = std::fs::remove_dir_all(dir);
}

/// `motor empaquetar`: el IDE para clase funciona con su Python, y un juego
/// exportado desde ahí también (copia el Python del paquete).
#[test]
fn el_paquete_para_clase_lleva_su_python() {
    let dir = std::env::temp_dir()
        .join("motor_cli_pruebas")
        .join(format!("paquete-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let examples = dir.join("ejemplos");
    let status = Command::new(MOTOR)
        .args(["new", "--plantilla", "colisiones"])
        .arg(examples.join("llaves"))
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    let script = examples.join("llaves").join("scripts").join("juego.py");
    let mut code = std::fs::read_to_string(&script).unwrap();
    code.push_str("\nimport sys\nprint('prefijo', sys.prefix)\n");
    std::fs::write(&script, code).unwrap();

    let package = dir.join("Motor");
    let out = Command::new(MOTOR)
        .arg("empaquetar")
        .arg(&package)
        .arg("--ejemplos")
        .arg(&examples)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("Ejemplos: llaves"), "{text}");
    let (ide, motor) = if cfg!(windows) {
        (package.join("Motor IDE.exe"), package.join("motor.exe"))
    } else {
        (package.join("Motor.sh"), package.join("motor.sh"))
    };
    assert!(ide.is_file() && motor.is_file(), "{text}");
    assert!(package.join("LEEME.txt").is_file());

    // El ejemplo se ejecuta con el Python del paquete.
    let example = package.join("ejemplos").join("llaves");
    let report = run_headless(&motor, &example);
    assert!(report.contains("\"ok\":true"), "{report}");
    let prefix = package.to_string_lossy().replace('\\', "\\\\");
    assert!(report.contains(&format!("prefijo {prefix}")), "{report}");

    // Exportar desde el paquete: el juego lleva una copia de ese Python.
    let mut cmd = if cfg!(windows) {
        Command::new(&motor)
    } else {
        let mut c = Command::new("sh");
        c.arg(&motor);
        c
    };
    let exported = dir.join("exportado");
    let out = cmd
        .arg("export")
        .arg(&example)
        .arg("--destino")
        .arg(&exported)
        .env_remove("PYTHONHOME")
        .env_remove("PYTHONPATH")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let launcher = std::fs::read_dir(&exported)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            let name = p.file_name().unwrap().to_string_lossy();
            name.ends_with(if cfg!(windows) { ".exe" } else { ".sh" })
        })
        .unwrap_or_else(|| panic!("sin ejecutable: {text}"));
    let report = run_headless(&launcher, &exported.join("juego"));
    assert!(report.contains("\"ok\":true"), "{report}");
    let prefix = exported.to_string_lossy().replace('\\', "\\\\");
    assert!(report.contains(&format!("prefijo {prefix}")), "{report}");

    // Volver a empaquetar en la misma carpeta la reemplaza.
    let again = Command::new(MOTOR)
        .arg("empaquetar")
        .arg(&package)
        .output()
        .unwrap();
    assert!(again.status.success());
    assert!(!package.join("ejemplos").exists());
    let _ = std::fs::remove_dir_all(dir);
}

fn run_headless(launcher: &Path, game: &Path) -> String {
    let mut cmd = if cfg!(windows) {
        Command::new(launcher)
    } else {
        let mut c = Command::new("sh");
        c.arg(launcher);
        c
    };
    let mut child = cmd
        .arg("__ejecutar")
        .env_remove("PYTHONHOME")
        .env_remove("PYTHONPATH")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let request = serde_json::json!({ "raiz": game, "segundos": 0.5 });
    child
        .stdin
        .take()
        .unwrap()
        .write_all(request.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}
