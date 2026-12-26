//! Suite de integración headless (sin ventana): verifica extremo a extremo
//! creación de proyecto en blanco, sprites PNG sin conflicto imagen/forma,
//! ejecución de scripts Python en el motor y detección de script eliminado.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

const MOTOR: &str = env!("CARGO_BIN_EXE_motor");

fn run_headless(project: &Path, seconds: f32) -> Value {
    let req = json!({
        "raiz": project,
        "segundos": seconds
    });
    let mut child = Command::new(MOTOR)
        .arg("__ejecutar")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("lanzar motor __ejecutar");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(req.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    serde_json::from_str(stdout.trim()).unwrap_or_else(|e| {
        panic!(
            "respuesta inválida ({e}): stdout={stdout}\nstderr={}",
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

fn write_tiny_png(path: &Path) {
    // PNG RGBA 1x1 mínimo válido (cian).
    const PNG_1X1: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x78,
        0xFC, 0xFF, 0xFF, 0x3F, 0x00, 0x06, 0x29, 0x02, 0x1E, 0x8D, 0x96, 0x47, 0xC4, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, PNG_1X1).unwrap();
}

#[test]
fn flujo_headless_proyecto_en_blanco_sprite_y_script_eliminado() {
    let dir = std::env::temp_dir()
        .join("motor_cli_pruebas")
        .join(format!("headless-suite-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let project = dir.join("MiJuego");

    // 1. Crear proyecto en blanco real desde la CLI (--plantilla vacio).
    let st = Command::new(MOTOR)
        .args(["new", project.to_str().unwrap(), "--plantilla", "vacio"])
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(st.success());
    assert!(project.join("proyecto.json").is_file());
    assert!(project.join("escenas/principal.json").is_file());
    assert!(!project.join("scripts/jugador.py").exists());

    // 2. Proyecto vacío arranca y corre sin errores en modo headless.
    let rep0 = run_headless(&project, 0.1);
    assert_eq!(rep0["ok"], json!(true), "proyecto vacío falló: {rep0}");

    // 3. Añadir un sprite PNG y un script Python, validando que no haya conflicto imagen/forma.
    write_tiny_png(&project.join("imagenes/heroe.png"));
    std::fs::write(
        project.join("scripts/heroe.py"),
        "from motor import Script\n\nclass Heroe(Script):\n    pasos = 0\n    def on_update(self, dt):\n        self.pasos += 1\n",
    )
    .unwrap();
    std::fs::write(
        project.join("escenas/principal.json"),
        json!({
            "nombre": "Principal",
            "fondo": "#101624",
            "entidades": [{
                "nombre": "heroe",
                "posicion": [80.0, 60.0],
                "componentes": {
                    "sprite": { "imagen": "imagenes/heroe.png" },
                    "script": "heroe.Heroe"
                }
            }]
        })
        .to_string(),
    )
    .unwrap();

    let rep1 = run_headless(&project, 0.25);
    assert_eq!(rep1["ok"], json!(true), "escena con sprite+script falló: {rep1}");
    let ents = rep1["entidades"].as_array().unwrap();
    assert_eq!(ents.len(), 1);
    assert!(
        ents[0]["campos"]["pasos"].as_u64().unwrap_or(0) >= 10,
        "el script debió avanzar múltiples cuadros: {rep1}"
    );

    // 4. Eliminar scripts/heroe.py mientras la entidad sigue referenciándolo:
    //    el motor debe reportar el conflicto claramente en lugar de fallar en silencio.
    std::fs::remove_file(project.join("scripts/heroe.py")).unwrap();
    let rep2 = run_headless(&project, 0.1);
    assert_eq!(
        rep2["ok"],
        json!(false),
        "debió reportar conflicto al borrar el script: {rep2}"
    );

    // 5. Desvincular el script de la entidad: la entidad permanece y corre sin error.
    std::fs::write(
        project.join("escenas/principal.json"),
        json!({
            "nombre": "Principal",
            "fondo": "#101624",
            "entidades": [{
                "nombre": "heroe",
                "posicion": [80.0, 60.0],
                "componentes": {
                    "sprite": { "imagen": "imagenes/heroe.png" }
                }
            }]
        })
        .to_string(),
    )
    .unwrap();
    let rep3 = run_headless(&project, 0.1);
    assert_eq!(
        rep3["ok"],
        json!(true),
        "tras desvincular el script debió correr limpio: {rep3}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
