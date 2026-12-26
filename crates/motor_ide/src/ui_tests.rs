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
        create_project: Some(Arc::new(|dir: &Path, template: &str| {
            std::fs::create_dir_all(dir.join("scripts")).map_err(|e| e.to_string())?;
            std::fs::write(dir.join("proyecto.json"), r#"{ "titulo": "Nuevo" }"#)
                .map_err(|e| e.to_string())?;
            if template != "basica" {
                std::fs::write(dir.join("GUIA.md"), format!("# Guía de {template}\n"))
                    .map_err(|e| e.to_string())?;
            }
            std::fs::write(dir.join("scripts").join("a.py"), "x = 1\n").map_err(|e| e.to_string())
        })),
        templates: ["basica", "movimiento"]
            .iter()
            .map(|id| crate::TemplateInfo {
                id: (*id).to_owned(),
                title: if *id == "basica" {
                    "Básica"
                } else {
                    "Movimiento"
                }
                .to_owned(),
                summary: format!("Plantilla {id}."),
            })
            .collect(),
        examples: Vec::new(),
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

#[test]
fn exportar_revisa_antes_y_lanza_motor_export() {
    let dir = temp("exportar");
    let root = dir.join("juego");
    write(
        &root,
        "proyecto.json",
        r#"{ "titulo": "Prueba", "escena": "escenas/a.json" }"#,
    );
    write(&root, "escenas/a.json", r#"{ "nombre": "A" }"#);
    write(&root, "scripts/a.py", "def f()\n    x = 1\n");
    let mut h = harness(options(&dir, Some(root.clone()), Some("scripts/a.py")));

    h.get_by_label("Exportar").click();
    h.run_steps(2);
    h.get_by_label("Exportar el juego");
    h.get_by_label("Crear también un .zip (para entregarlo o enviarlo)");
    h.get_all_by_label("Exportar").last().unwrap().click();
    h.run_steps(3);
    // Con un error de sintaxis no se exporta.
    h.get_by_label_contains("No se exportó: hay");

    write(&root, "scripts/a.py", "x = 1\n");
    std::thread::sleep(Duration::from_millis(1100));
    h.run_steps(3);
    h.get_by_label("Exportar").click();
    h.run_steps(2);
    h.get_all_by_label("Exportar").last().unwrap().click();
    h.run_steps(3);
    // Sin errores, lanza `motor export` (aquí el ejecutable no existe).
    h.get_by_label_contains("no se pudo ejecutar");
    let _ = std::fs::remove_dir_all(dir);
}
#[test]
fn crear_un_proyecto_desde_una_plantilla_abre_su_guia() {
    let dir = temp("plantilla");
    let mut h = harness(options(&dir, None, None));
    h.get_by_label("Plantilla basica.");
    h.get_by_role(Role::ComboBox).click();
    h.run_steps(2);
    h.get_by_label("Movimiento").click();
    h.run_steps(2);
    h.get_by_label("Plantilla movimiento. Trae una GUIA.md con explicaciones y retos.");
    h.get_by_role(Role::TextInput).focus();
    h.run_steps(1);
    h.get_by_role(Role::TextInput).type_text("Carrera");
    h.run_steps(1);
    h.get_by_label("Crear proyecto").click();
    h.run_steps(4);
    assert!(dir.join("nuevos").join("Carrera").join("GUIA.md").is_file());
    assert_eq!(
        h.get_by_role(Role::MultilineTextInput).value().as_deref(),
        Some("# Guía de movimiento\n")
    );
    let _ = std::fs::remove_dir_all(dir);
}
#[test]
fn la_bienvenida_ofrece_los_ejemplos_del_paquete() {
    let dir = temp("ejemplos");
    let example = dir.join("ejemplos").join("mazmorra");
    std::fs::create_dir_all(example.join("scripts")).unwrap();
    std::fs::write(
        example.join("proyecto.json"),
        r#"{ "titulo": "La mazmorra" }"#,
    )
    .unwrap();
    std::fs::write(example.join("scripts").join("a.py"), "x = 1\n").unwrap();
    let mut opts = options(&dir, None, None);
    opts.examples = vec![example.clone()];
    let mut h = harness(opts);
    h.get_by_label("Ejemplos");
    h.get_by_label_contains("La mazmorra").click();
    h.run_steps(3);
    h.get_by_label("PROYECTO");
    let config = std::fs::read_to_string(dir.join("ide.json")).unwrap();
    assert!(config.contains("mazmorra"), "{config}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn correccion_rapida_en_codigo() {
    let dir = temp("quickfix");
    let root = dir.join("juego");
    write(&root, "proyecto.json", r#"{ "titulo": "Prueba" }"#);
    write(
        &root,
        "scripts/a.py",
        "from motor import Input\nd = Input.vectr()\n",
    );
    let mut h = harness(options(&dir, Some(root.clone()), Some("scripts/a.py")));
    wait_check(&mut h);
    h.get_by_label_contains("Corregir → vector").click();
    h.run_steps(2);
    assert_eq!(
        h.get_by_role(Role::MultilineTextInput).value().as_deref(),
        Some("from motor import Input\nd = Input.vector()\n")
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn escena_libre_sin_tilemap() {
    let dir = temp("escena_libre");
    let root = dir.join("juego");
    write(
        &root,
        "proyecto.json",
        r#"{ "titulo": "Prueba", "escena": "escenas/menu.json" }"#,
    );
    write(
        &root,
        "escenas/menu.json",
        r##"{ "nombre": "Menú", "fondo": "#10121a", "entidades": [{ "nombre": "titulo", "posicion": [40, 20] }] }"##,
    );
    let mut h = harness(options(&dir, Some(root.clone()), Some("escenas/menu.json")));
    h.run_steps(2);
    h.get_by_label("escena libre");
    h.get_by_label("titulo");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn quitar_y_reagregar_sprite_sin_conflicto_de_formas() {
    let dir = temp("sprite_remove");
    let root = dir.join("juego");
    write(
        &root,
        "proyecto.json",
        r#"{ "titulo": "Prueba", "escena": "escenas/principal.json" }"#,
    );
    write(
        &root,
        "escenas/principal.json",
        r##"{ "nombre": "P", "entidades": [{ "nombre": "jugador", "posicion": [60, 60], "componentes": { "sprite": { "forma": "caja", "tamano": [16, 16], "color": "#5cc15a" } } }] }"##,
    );
    let mut h = harness(options(&dir, Some(root.clone()), Some("escenas/principal.json")));
    h.run_steps(2);
    h.get_by_label("jugador").click();
    h.run_steps(2);
    h.get_by_label("Sprite (aspecto)");
    // Quitar el componente sprite usando el botón × de la tarjeta.
    h.get_by_role_and_label(Role::Button, "×").click();
    h.run_steps(2);
    assert!(h.query_by_label("Sprite (aspecto)").is_none());
    // Volver a agregar + sprite no debe generar clave conflictiva "forma".
    h.get_by_label("+ sprite").click();
    h.run_steps(2);
    h.get_by_label("Sprite (aspecto)");
    // Guardar y comprobar que el JSON guardado es válido y sin "forma" redundante.
    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run_steps(2);
    let saved = std::fs::read_to_string(full(&root, "escenas/principal.json")).unwrap();
    let v: serde_json::Value = serde_json::from_str(&saved).unwrap();
    let sp = &v["entidades"][0]["componentes"]["sprite"];
    assert!(sp.get("forma").is_none(), "no debe quedar 'forma': {sp}");
    assert!(sp.get("tamano").is_some(), "debe tener 'tamano': {sp}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn script_eliminado_muestra_aviso_y_se_desvincula() {
    let dir = temp("script_borrado");
    let root = dir.join("juego");
    write(
        &root,
        "proyecto.json",
        r#"{ "titulo": "Prueba", "escena": "escenas/principal.json" }"#,
    );
    write(
        &root,
        "escenas/principal.json",
        r#"{ "nombre": "P", "entidades": [{ "nombre": "jugador", "posicion": [60, 60], "componentes": { "script": "jugador.Jugador" } }] }"#,
    );
    let mut h = harness(options(&dir, Some(root.clone()), Some("escenas/principal.json")));
    h.run_steps(2);
    h.get_by_label("jugador").click();
    h.run_steps(2);
    h.get_by_label_contains("fue eliminado");
    h.get_by_label("Desvincular").click();
    h.run_steps(2);
    assert!(h.query_by_label_contains("fue eliminado").is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn escena_vacia_coloca_objeto_con_un_clic() {
    let dir = temp("vacia_clic");
    let root = dir.join("juego");
    write(
        &root,
        "proyecto.json",
        r#"{ "titulo": "Prueba", "escena": "escenas/principal.json" }"#,
    );
    write(
        &root,
        "escenas/principal.json",
        r##"{ "nombre": "P", "fondo": "#101624", "entidades": [] }"##,
    );
    let mut h = harness(options(&dir, Some(root.clone()), None));
    h.run_steps(2);
    h.get_by_label("Tu lienzo está en blanco");
    h.get_by_label("Añadir objeto").click();
    h.run_steps(2);
    assert!(h.query_by_label("Tu lienzo está en blanco").is_none());
    h.get_by_label("objeto_1");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn logo_pyrust_engine_decodifica_correctamente() {
    let icon = crate::icons::window_icon();
    assert_eq!(icon.width, 128);
    assert_eq!(icon.height, 128);
    assert_eq!(icon.rgba.len(), 128 * 128 * 4);
}

#[test]
fn barra_menu_opcional_y_atajos() {
    let dir = temp("menu_bar");
    let root = dir.join("juego");
    write(
        &root,
        "proyecto.json",
        r#"{ "titulo": "Prueba", "escena": "escenas/principal.json" }"#,
    );
    write(
        &root,
        "escenas/principal.json",
        r##"{ "nombre": "P", "fondo": "#101624", "entidades": [] }"##,
    );
    let mut h = harness(options(&dir, Some(root), Some("escenas/principal.json")));
    h.run_steps(2);
    // Oculta por defecto para mantener el HUD limpio.
    assert!(h.query_by_label("Archivo").is_none());
    // Ctrl+Shift+M activa la barra de menús clásica opcional.
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::M);
    h.run_steps(2);
    h.get_by_label("Archivo");
    assert!(h.query_all_by_label("Escena").count() >= 2);
    h.get_by_label("Objetos");
    h.get_by_label("Herramientas");
    h.get_by_label("Ayuda").click();
    h.run_steps(2);
    h.get_by_label("Atajos de teclado…").click();
    h.run_steps(2);
    h.get_by_label("Abrir o crear su script Python");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn barra_seccionada_fondos_y_historial() {
    let dir = temp("etapa1_toolbar");
    let root = dir.join("juego");
    write(
        &root,
        "proyecto.json",
        r#"{ "titulo": "Prueba", "escena": "escenas/principal.json" }"#,
    );
    write(
        &root,
        "escenas/principal.json",
        r##"{ "nombre": "P", "fondo": "#101624", "entidades": [] }"##,
    );
    let mut h = harness(options(&dir, Some(root.clone()), Some("escenas/principal.json")));
    h.run_steps(2);
    // Secciones claras de la barra de herramientas + chip guía contextual.
    h.get_by_label("ESCENARIO");
    h.get_by_label("OBJETOS");
    h.get_by_label("VISOR");
    h.get_by_label("HISTORIAL");
    h.get_by_label_contains("Paso 1:");

    // Abrir Fondos y Capas y elegir preset Cielo.
    h.get_by_label("Fondos y Capas").click();
    h.run_steps(2);
    h.get_by_label("Cielo").click();
    h.run_steps(2);
    // Cerrar popover con Escape y añadir objeto desde la barra.
    h.key_press(Key::Escape);
    h.run_steps(2);
    h.get_by_label("Objeto").click();
    h.run_steps(2);
    h.get_by_label("objeto_1");

    // Historial visible debe mostrar 2 acciones y permitir deshacer 2 pasos de 1 clic.
    h.get_by_label("Historial (2)").click();
    h.run_steps(2);
    h.get_by_label("↶ 1. Colocar objeto");
    h.get_by_label("↶ 2. Cambiar fondo").click();
    h.run_steps(2);
    assert!(h.query_by_label("objeto_1").is_none());
    h.get_by_label("Historial (0)");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn herencia_prefab_personalizar_y_restaurar() {
    let dir = temp("herencia_prefab");
    let root = dir.join("juego");
    write(
        &root,
        "proyecto.json",
        r#"{ "titulo": "Prueba", "escena": "escenas/principal.json" }"#,
    );
    write(
        &root,
        "prefabs/limo.json",
        r##"{ "componentes": { "sprite": { "color": "#22e58b", "tamano": [16, 16] }, "etiquetas": ["enemigo"] } }"##,
    );
    write(
        &root,
        "escenas/principal.json",
        r##"{ "nombre": "P", "entidades": [{ "prefab": "limo", "posicion": [48, 48] }] }"##,
    );
    let mut h = harness(options(&dir, Some(root), Some("escenas/principal.json")));
    h.run_steps(2);
    h.get_by_label("prefab limo").click();
    h.run_steps(2);
    // Los componentes heredados aparecen marcados como «(del prefab «limo»)».
    assert!(h.query_all_by_label("(del prefab «limo»)").count() >= 2);
    // Personalizar el primer componente heredado (Sprite).
    h.get_all_by_label("Personalizar aquí")
        .next()
        .expect("botón Personalizar aquí")
        .click();
    h.run_steps(2);
    h.get_by_label("(personalizado)");
    // Restaurar devuelve el componente al estado heredado sin dejar sobreescritura.
    h.get_by_label("Restaurar").click();
    h.run_steps(2);
    assert!(h.query_by_label("(personalizado)").is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn sprites_galeria_contorno_capas_y_colocar_en_escena() {
    let dir = temp("etapa2_sprites");
    let root = dir.join("juego");
    write(
        &root,
        "proyecto.json",
        r#"{ "titulo": "Prueba", "escena": "escenas/principal.json" }"#,
    );
    write(
        &root,
        "escenas/principal.json",
        r##"{ "nombre": "P", "fondo": "#101624", "entidades": [] }"##,
    );
    let mut h = harness(options(&dir, Some(root.clone()), Some("escenas/principal.json")));
    h.run_steps(2);

    // Ir a la pestaña Sprites y abrir la Galería de plantillas pixel-art.
    h.get_by_label("Sprites").click();
    h.run_steps(2);
    h.get_by_label("Galería de plantillas…").click();
    h.run_steps(2);
    h.get_by_label("Galería de plantillas pixel-art");
    h.get_by_label("Crear y editar").click();
    h.run_steps(2);

    // Se creó imagenes/heroe.png y se ven capas, tramado 2×2 y contorno 1px.
    assert!(full(&root, "imagenes/heroe.png").is_file());
    h.get_by_label("CAPAS");
    h.get_by_label("Detalles");
    h.get_by_label("Base");
    h.get_by_label("Fondo");
    h.get_by_label("Tramado 2×2");
    h.get_by_label("Contorno 1px").click();
    h.run_steps(2);

    // Flujo directo Sprite -> Escena en 1 clic: guarda, crea prefab y lo coloca en la escena.
    h.get_by_label("Colocar en escena").click();
    h.run_steps(3);
    assert!(full(&root, "prefabs/heroe.json").is_file());
    h.get_by_label("prefab heroe");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn estudio_audio_presets_adsr_y_secuenciador_wav() {
    let dir = temp("etapa2_audio");
    let root = dir.join("juego");
    write(
        &root,
        "proyecto.json",
        r#"{ "titulo": "Prueba", "escena": "escenas/principal.json" }"#,
    );
    write(
        &root,
        "escenas/principal.json",
        r##"{ "nombre": "P", "fondo": "#101624", "entidades": [] }"##,
    );
    let mut h = harness(options(&dir, Some(root.clone()), Some("escenas/principal.json")));
    h.run_steps(2);

    // Abrir la pestaña de Audio del dock inferior y lanzar el Estudio de Audio 8-bit.
    h.get_by_label("Audio").click();
    h.run_steps(2);
    h.get_by_label("+ Estudio de Audio 8-bit").click();
    h.run_steps(2);

    // Categorías de presets + controles ADSR y efectos retro visibles.
    h.get_by_label("UI y Botones").click();
    h.run_steps(2);
    h.get_by_label("Clic");
    h.get_by_label("Abrir modal");
    h.get_by_label("Envolvente ADSR:");
    h.get_by_label("Efectos Retro:");

    // Cambiar al mini-secuenciador de fanfarrias y exportar a sonidos/fanfarria_victoria.wav.
    h.get_by_label("Secuenciador (Melodías)").click();
    h.run_steps(2);
    h.get_by_label("Fanfarria Victoria");
    h.get_by_label("Do6");
    h.get_by_label("Do5");
    h.get_by_label("Guardar melodía en sonidos/").click();
    h.run_steps(2);

    let wav_path = full(&root, "sonidos/fanfarria_victoria.wav");
    assert!(wav_path.is_file(), "debe exportar la melodía a WAV");
    let bytes = std::fs::read(&wav_path).unwrap();
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    let _ = std::fs::remove_dir_all(dir);
}
