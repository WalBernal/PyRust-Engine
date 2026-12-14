//! Servidor MCP del motor (`motor mcp`).
//!
//! Con él, un agente de IA (Claude Code, Gemini CLI, Antigravity, Claude
//! Desktop... cualquier cliente MCP) puede trabajar en un proyecto con las
//! mismas operaciones que el IDE: leer y escribir scripts, pintar el mapa,
//! colocar entidades, revisar el proyecto, **ejecutar el juego sin ventana**
//! para comprobar qué pasa y hacer capturas.
//!
//! - Habla JSON-RPC por la entrada y la salida estándar (una línea por
//!   mensaje), como pide MCP.
//! - Cada archivo que cambia se apunta antes en el registro del proyecto
//!   ([`motor_ide::journal`]); el IDE lo muestra en vivo y lo puede deshacer.
//! - El juego se ejecuta en otro proceso (`motor __ejecutar`): si un script se
//!   cuelga o el motor falla, el servidor sigue vivo.
//! - En modo docente (`"asistente": "pistas"` en `proyecto.json`) solo hay
//!   herramientas de lectura y el agente recibe la instrucción de explicar y
//!   dar pistas en lugar de escribir la solución.

mod base64;
mod logs;
mod protocol;
mod run;
mod scenes;
mod tools;

use std::io::{BufRead, Write};
use std::path::PathBuf;

pub use protocol::Server;
pub use run::{RunRequest, child_main};

/// Con qué trabaja el servidor.
#[derive(Debug, Clone)]
pub struct Options {
    /// Carpeta del proyecto.
    pub root: PathBuf,
    /// Ejecutable `motor` (para ejecutar el juego y hacer capturas).
    pub motor_exe: PathBuf,
}

/// Atiende a un cliente MCP por la entrada y la salida estándar hasta que
/// cierre la conexión.
pub fn serve(options: Options) -> Result<(), String> {
    logs::install();
    let mut server = Server::new(options)?;
    log::info!("servidor MCP listo para {}", server.root().display());
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = server.handle_line(&line) {
            writeln!(stdout, "{reply}").map_err(|e| e.to_string())?;
            stdout.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
