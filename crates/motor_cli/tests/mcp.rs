//! El hito de la Etapa 6, como prueba: un "agente" habla con `motor mcp` por
//! la entrada y la salida estándar, crea un enemigo que patrulla entre dos
//! puntos, lo coloca, ejecuta el juego sin ventana y comprueba que va y vuelve.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

const MOTOR: &str = env!("CARGO_BIN_EXE_motor");

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl Client {
    fn start(dir: &PathBuf) -> Self {
        let mut child = Command::new(MOTOR)
            .arg("mcp")
            .arg(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            stdin,
            stdout,
            next_id: 0,
        }
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let msg =
            json!({ "jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params });
        writeln!(self.stdin, "{msg}").unwrap();
        self.stdin.flush().unwrap();
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}"));
        assert_eq!(reply["id"], self.next_id, "{reply}");
        reply
    }

    /// Llama a una herramienta y devuelve (texto, ¿error?).
    fn tool(&mut self, name: &str, args: Value) -> (String, bool) {
        let reply = self.request("tools/call", json!({ "name": name, "arguments": args }));
        let result = &reply["result"];
        let text = result["content"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|c| c["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        (text, result["isError"].as_bool().unwrap_or(false))
    }

    fn ok(&mut self, name: &str, args: Value) -> String {
        let (text, error) = self.tool(name, args);
        assert!(!error, "{name} falló:\n{text}");
        text
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

const GUARDIA: &str = r#"from motor import Script, Vec2


class Guardia(Script):
    """Patrulla entre su punto de partida y otro a la derecha."""

    velocidad = 40.0
    distancia = 64.0

    def on_start(self):
        self.inicio = self.position.x
        self.direccion = 1
        self.vueltas = 0

    def on_update(self, dt):
        x = self.position.x
        if self.direccion > 0 and x >= self.inicio + self.distancia:
            self.direccion = -1
            self.vueltas += 1
            print("media vuelta")
        elif self.direccion < 0 and x <= self.inicio:
            self.direccion = 1
        self.velocity = Vec2(self.velocidad * self.direccion, 0)
"#;

#[test]
fn un_agente_crea_un_enemigo_que_patrulla() {
    let dir = std::env::temp_dir()
        .join("motor_cli_pruebas")
        .join(format!("mcp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let status = Command::new(MOTOR)
        .arg("new")
        .arg(&dir)
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    assert!(dir.join("AGENTS.md").is_file() && dir.join(".mcp.json").is_file());

    let mut mcp = Client::start(&dir);
    let init = mcp.request(
        "initialize",
        json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "prueba", "version": "1" } }),
    );
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert!(
        init["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("ejecutar_juego")
    );
    let tools = mcp.request("tools/list", json!({}));
    assert!(tools["result"]["tools"].as_array().unwrap().len() >= 15);

    // El agente mira el proyecto y escribe el script.
    assert!(mcp.ok("ver_escena", json!({})).contains("24×14 celdas"));
    mcp.ok(
        "crear_script",
        json!({ "nombre": "guardia", "motivo": "enemigo que patrulla" }),
    );
    let saved = mcp.ok(
        "escribir_archivo",
        json!({ "ruta": "scripts/guardia.py", "contenido": GUARDIA, "motivo": "lógica de patrulla" }),
    );
    assert!(saved.contains("sin problemas"), "{saved}");

    // Lo coloca en la fila 11, columna 2 (abajo a la izquierda, sin obstáculos).
    let placed = mcp.ok(
        "colocar_entidad",
        json!({
            "nombre": "guardia", "celda": [2, 11], "script": "guardia.Guardia", "campos": { "distancia": 96 },
            "componentes": {
                "sprite": { "forma": "caja", "tamano": [12, 12], "color": "#e8384f" },
                "colisionador": { "forma": "caja", "tamano": [12, 12] },
                "personaje": { "gravedad": 0 },
                "etiquetas": ["enemigo"]
            }
        }),
    );
    assert!(placed.contains("(40.0, 40.0)"), "{placed}");

    // Y lo comprueba: va hasta x ≈ 136 y vuelve.
    let report = mcp.ok(
        "ejecutar_juego",
        json!({ "segundos": 5, "seguir": ["guardia"], "cada": 0.25 }),
    );
    assert!(report.contains("✅"), "{report}");
    assert!(report.contains("media vuelta"), "{report}");
    let xs: Vec<f32> = report
        .lines()
        .filter_map(|l| l.split("guardia (").nth(1))
        .filter_map(|rest| rest.split(',').next()?.trim().parse().ok())
        .collect();
    let max = xs.iter().copied().fold(f32::MIN, f32::max);
    assert!(xs.len() >= 15, "{report}");
    assert!((130.0..=142.0).contains(&max), "{xs:?}");
    assert!(*xs.last().unwrap() < max - 30.0, "no volvió: {xs:?}");
    assert!(report.contains("\"vueltas\":1"), "{report}");

    // ¿Cuánto tarda? El agente ve el tiempo de cada parte y de cada script.
    let perf = mcp.ok("medir_rendimiento", json!({ "segundos": 1 }));
    assert!(perf.contains("ms por cuadro"), "{perf}");
    assert!(perf.contains("Scripts más lentos"), "{perf}");
    assert!(perf.contains("Guardia.on_"), "{perf}");

    // Un error de ejecución se ve con archivo, línea y pista.
    mcp.ok(
        "escribir_archivo",
        json!({ "ruta": "scripts/guardia.py", "contenido": GUARDIA.replace("self.velocidad *", "self.velocidd *") }),
    );
    let report = mcp.ok("ejecutar_juego", json!({ "segundos": 1 }));
    assert!(
        report.contains("❌") && report.contains("línea 23") && report.contains("velocidad"),
        "{report}"
    );

    // Todo queda en el historial y se puede deshacer.
    let history = mcp.ok("historial_cambios", json!({}));
    assert!(
        history.contains("colocar") || history.contains("escenas/principal.json"),
        "{history}"
    );
    mcp.ok("deshacer_cambio", json!({}));
    assert_eq!(
        std::fs::read_to_string(dir.join("scripts").join("guardia.py")).unwrap(),
        GUARDIA
    );
    // Modo aula: un bucle infinito se corta con un error que señala la línea.
    let config = std::fs::read_to_string(dir.join("proyecto.json")).unwrap();
    let config = config.trim_end().trim_end_matches('}').to_owned()
        + ",\n  \"aula\": { \"tiempo_maximo\": 0.5, \"modulos\": [\"math\"] }\n}\n";
    mcp.ok(
        "escribir_archivo",
        json!({ "ruta": "proyecto.json", "contenido": config }),
    );
    mcp.ok(
        "escribir_archivo",
        json!({ "ruta": "scripts/guardia.py", "contenido": GUARDIA.replace(
            "        x = self.position.x\n",
            "        x = self.position.x\n        while x > 0:\n            pass\n",
        ) }),
    );
    let started = std::time::Instant::now();
    let report = mcp.ok("ejecutar_juego", json!({ "segundos": 1 }));
    assert!(started.elapsed().as_secs_f32() < 10.0);
    assert!(
        report.contains("ScriptTimeout") && report.contains("línea 17") && report.contains("bucle"),
        "{report}"
    );
    // Y un módulo fuera de la lista se avisa antes de ejecutar.
    mcp.ok(
        "escribir_archivo",
        json!({ "ruta": "scripts/guardia.py", "contenido": format!("import random\n{GUARDIA}") }),
    );
    let report = mcp.ok("ejecutar_juego", json!({ "segundos": 0.2 }));
    assert!(report.contains("no se usa el módulo «random»"), "{report}");
    let (text, error) = mcp.tool(
        "escribir_archivo",
        json!({ "ruta": "../fuera.py", "contenido": "x" }),
    );
    assert!(error && text.contains("ruta no válida"), "{text}");

    drop(mcp);
    let _ = std::fs::remove_dir_all(dir);
}
