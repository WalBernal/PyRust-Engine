//! Cada plantilla por tema crea un proyecto que pasa la revisión del IDE y
//! funciona: se ejecuta sin ventana (con teclas simuladas) sin errores.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;

use motor_ide::api::Api;
use motor_ide::check::{Severity, SyntaxChecker, check_project};
use motor_ide::project::ProjectFiles;
use serde_json::{Value, json};

const MOTOR: &str = env!("CARGO_BIN_EXE_motor");

fn run(root: &Path, request: Value) -> Value {
    let mut request = request;
    request["raiz"] = json!(root);
    let mut child = Command::new(MOTOR)
        .arg("__ejecutar")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(request.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)))
}

fn entity<'a>(report: &'a Value, name: &str) -> &'a Value {
    report["entidades"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["nombre"] == name)
        .unwrap_or_else(|| panic!("no está «{name}»: {report:#}"))
}

#[test]
fn todas_las_plantillas_funcionan() {
    let dir = std::env::temp_dir()
        .join("motor_cli_pruebas")
        .join(format!("plantillas-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let api = Api::parse(motor_python::STUB);
    let checker: SyntaxChecker = Arc::new(|text: &str, rel: &str| {
        motor_python::check_syntax(text, rel).map(|i| i.map(|i| (i.line, i.column, i.message)))
    });
    let ids = [
        "basica",
        "movimiento",
        "colisiones",
        "estados",
        "enemigos",
        "interfaz",
        "guardado",
    ];
    for id in ids {
        let root = dir.join(id);
        let out = Command::new(MOTOR)
            .args(["new", root.to_str().unwrap(), "--plantilla", id])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{id}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(root.join("GUIA.md").is_file(), id != "basica", "{id}");

        let files = ProjectFiles::scan(&root);
        let problems = check_project(&root, &files, Some(&checker), &api);
        let errors: Vec<_> = problems
            .iter()
            .filter(|p| p.severity == Severity::Error)
            .map(|p| format!("{}:{} {}", p.rel, p.line, p.message))
            .collect();
        assert!(errors.is_empty(), "{id}: {errors:#?}");

        // Moverse un poco en todas las direcciones.
        let report = run(
            &root,
            json!({
                "segundos": 4,
                "teclas": [
                    { "tecla": "RIGHT", "desde": 0.2, "hasta": 1.0 },
                    { "tecla": "SPACE", "desde": 0.5, "hasta": 0.6 },
                    { "tecla": "DOWN", "desde": 1.0, "hasta": 2.0 },
                    { "tecla": "LEFT", "desde": 2.0, "hasta": 3.0 },
                    { "tecla": "UP", "desde": 3.0, "hasta": 4.0 }
                ]
            }),
        );
        assert_eq!(report["ok"], true, "{id}: {report:#}");
    }

    // Detalles de algunas plantillas.
    let guardado = run(&dir.join("guardado"), json!({ "segundos": 0.2 }));
    assert_eq!(
        entity(&guardado, "juego")["campos"]["datos"]["partidas"],
        2,
        "una por ejecución"
    );
    assert!(
        dir.join("guardado")
            .join("partidas")
            .join("progreso.json")
            .is_file()
    );

    let interfaz = run(
        &dir.join("interfaz"),
        json!({ "segundos": 1, "teclas": [{ "tecla": "ENTER", "desde": 0.3, "hasta": 0.4 }] }),
    );
    assert_eq!(
        entity(&interfaz, "jugador")["script"],
        "jugador.Jugador",
        "«Jugar» abre el nivel"
    );

    let enemigos = run(
        &dir.join("enemigos"),
        json!({ "segundos": 3, "seguir": ["guardia1"] }),
    );
    let xs: Vec<f64> = enemigos["muestras"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["posiciones"]["guardia1"][0].as_f64())
        .collect();
    assert!(
        xs.iter().copied().fold(0.0, f64::max) > 100.0,
        "patrulla: {xs:?}"
    );

    let estados = run(&dir.join("estados"), json!({ "segundos": 0.5 }));
    let limos: Vec<&Value> = estados["entidades"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["script"] == "limo.Limo")
        .collect();
    assert_eq!(limos.len(), 2);
    assert!(
        limos.iter().all(|l| l["campos"]["estado"] == "durmiendo"),
        "{limos:#?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}
