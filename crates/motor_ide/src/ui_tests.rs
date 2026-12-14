//! Pruebas de la interfaz: se pulsan botones y se escribe como lo haría una
//! persona (con `egui_kittest`, sin abrir ventanas).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{self, Key, Modifiers, Role};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use crate::IdeOptions;
use crate::app::IdeApp;
use crate::project::full;

/// API mínima del motor para completar y revisar nombres.
const STUB: &str = "class Script:\n    pass\n\nclass _Input:\n    def vector(self) -> Vec2:\n        \"\"\"Dirección de las flechas.\"\"\"\n    def key_down(self, key: str) -> bool: ...\n\nInput: _Input\n";

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join("motor_ide_pruebas")
        .join(format!("ui-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = full(root, rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Opciones de prueba: preferencias en `dir` (sin la guía de la primera vez)
/// y un `motor` que no existe (si se intentara ejecutar, se notaría).
fn options(dir: &Path, project: Option<PathBuf>, open: Option<&str>) -> IdeOptions {
    let config = dir.join("ide.json");
    let projects = dir.join("nuevos");
    std::fs::write(
        &config,
        serde_json::json!({ "guia_vista": true, "carpeta_proyectos": projects }).to_string(),
    )
    .unwrap();
    IdeOptions {
        project,
        open: open.map(str::to_owned),
        motor_exe: dir.join("motor-que-no-existe"),
        api_stub: STUB.to_owned(),
        // Simula el revisor de Python: solo conoce "falta ':'".
        syntax_checker: Some(Arc::new(|text: &str, _: &str| {
            Ok(text
                .lines()
                .position(|l| l.trim_start().starts_with("def ") && !l.trim_end().ends_with(':'))
                .map(|i| (i + 1, 1, "falta ':' al final de la línea".to_owned())))
        })),
        create_project: Some(Arc::new(|dir: &Path| {
            std::fs::create_dir_all(dir.join("scripts")).map_err(|e| e.to_string())?;
            std::fs::write(dir.join("proyecto.json"), r#"{ "titulo": "Nuevo" }"#)
                .map_err(|e| e.to_string())?;
            std::fs::write(dir.join("scripts").join("a.py"), "x = 1\n").map_err(|e| e.to_string())
        })),
        config_path: Some(config),
    }
}

fn harness(options: IdeOptions) -> Harness<'static, IdeApp> {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1400.0, 900.0))
        .build_eframe(move |cc| IdeApp::new(cc, options));
    h.run_steps(3);
    h
}

/// Deja pasar la espera de la revisión mientras se escribe.
fn wait_check(h: &mut Harness<'static, IdeApp>) {
    std::thread::sleep(Duration::from_millis(400));
    h.run_steps(3);
}

#[test]
fn bienvenida_crea_y_abre_un_proyecto() {
    let dir = temp("bienvenida");
    let mut h = harness(options(&dir, None, None));
    h.get_by_label("Nuevo juego");
    h.get_by_role(Role::TextInput).focus();
    h.run_steps(1);
    h.get_by_role(Role::TextInput).type_text("Mi juego");
    h.run_steps(1);
    h.get_by_label("Crear proyecto").click();
    h.run_steps(3);
    let project = dir.join("nuevos").join("Mi juego");
    assert!(project.join("proyecto.json").is_file());
    // Ya está dentro del proyecto: árbol, pestañas y botón de ejecutar.
    h.get_by_label("PROYECTO");
    h.get_by_label("Ejecutar");
    assert_eq!(
        h.get_all_by_label("a.py").count(),
        2,
        "en el árbol y en las pestañas"
    );
    // Y quedó entre los recientes.
    let config = std::fs::read_to_string(dir.join("ide.json")).unwrap();
    assert!(config.contains("Mi juego"), "{config}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn errores_al_escribir_y_antes_de_ejecutar() {
    let dir = temp("errores");
    let root = dir.join("juego");
    write(&root, "proyecto.json", r#"{ "titulo": "Prueba" }"#);
    write(
        &root,
        "scripts/a.py",
        "from motor import Input\n\nd = Input.vectr()\n",
    );
    let mut h = harness(options(&dir, Some(root.clone()), Some("scripts/a.py")));
    wait_check(&mut h);
    h.get_by_label_contains("Input no tiene 'vectr'. ¿Quisiste decir 'vector'?");

    h.get_by_label("Ejecutar").click();
    h.run_steps(3);
    h.get_by_label_contains("No se ejecutó: hay 1 error(es)");
    h.get_by_label_contains("scripts/a.py, línea 3");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn autocompletar_y_guardar() {
    let dir = temp("completar");
    let root = dir.join("juego");
    write(&root, "proyecto.json", r#"{ "titulo": "Prueba" }"#);
    write(&root, "scripts/b.py", "");
    let mut h = harness(options(&dir, Some(root.clone()), Some("scripts/b.py")));
    h.get_by_role(Role::MultilineTextInput).focus();
    h.run_steps(1);
    h.get_by_role(Role::MultilineTextInput)
        .type_text("d = Input.v");
    h.run_steps(1);
    h.get_by_role(Role::MultilineTextInput).type_text("e");
    h.run_steps(2);
    // La lista sugiere lo que tiene Input.
    h.get_by_label("vector");
    assert!(
        h.query_by_label("key_down").is_none(),
        "no empieza por 've'"
    );
    h.key_press(Key::Enter);
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run_steps(2);
    let saved = std::fs::read_to_string(full(&root, "scripts/b.py")).unwrap();
    assert_eq!(saved, "d = Input.vector()");
    wait_check(&mut h);
    h.get_by_label_contains("sin errores");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn entidades_en_el_mapa() {
    let dir = temp("mapa");
    let root = dir.join("juego");
    write(
        &root,
        "proyecto.json",
        r#"{ "titulo": "Prueba", "escena": "escenas/n.json" }"#,
    );
    write(
        &root,
        "prefabs/limo.json",
        r##"{ "componentes": { "sprite": { "color": "#00ff00" } } }"##,
    );
    write(
        &root,
        "escenas/n.json",
        r#"{ "nombre": "N", "tilemap": { "imagen": "imagenes/t.png", "tile": [16, 16], "leyenda": {}, "filas": ["....", "...."] },
             "entidades": [{ "prefab": "limo", "posicion": [8, 8] }] }"#,
    );
    let mut h = harness(options(&dir, Some(root.clone()), Some("escenas/n.json")));
    h.get_by_label("Mover entidades (V)").click();
    h.run_steps(2);
    h.get_by_label("prefab limo").click();
    h.run_steps(2);
    h.get_by_label("Inspector");
    h.get_by_label("Quitar").click();
    h.run_steps(2);
    assert!(h.query_by_label("prefab limo").is_none());
    h.get_by_label("● sin guardar");
    // Ctrl+Z la devuelve.
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    h.get_by_label("prefab limo");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn ver_y_deshacer_cambios_del_agente() {
    let dir = temp("agente");
    let root = dir.join("juego");
    write(&root, "proyecto.json", r#"{ "titulo": "Prueba" }"#);
    write(&root, "scripts/a.py", "x = 1\n");
    let mut h = harness(options(&dir, Some(root.clone()), Some("scripts/a.py")));
    assert!(h.query_by_label_contains("Cambios del agente").is_none());

    // Un agente (motor mcp) cambia el script.
    crate::journal::record(&root, "scripts/a.py", "subir x a 2").unwrap();
    std::fs::write(full(&root, "scripts/a.py"), "x = 2\n").unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    h.run_steps(3);
    h.get_by_label_contains("Agente: subir x a 2 (scripts/a.py)");
    h.get_by_label("El agente cambió scripts/a.py: subir x a 2");
    // El editor ya muestra el texto nuevo.
    assert_eq!(
        h.get_by_role(Role::MultilineTextInput).value().as_deref(),
        Some("x = 2\n")
    );

    h.get_by_label("Agente: 1 cambio(s)").click();
    h.run_steps(2);
    h.get_by_label("Deshacer").click();
    h.run_steps(3);
    assert_eq!(
        std::fs::read_to_string(full(&root, "scripts/a.py")).unwrap(),
        "x = 1\n"
    );
    h.get_by_label("deshecho");
    assert_eq!(
        h.get_by_role(Role::MultilineTextInput).value().as_deref(),
        Some("x = 1\n")
    );
    let _ = std::fs::remove_dir_all(dir);
}
