//! JSON-RPC 2.0 con los métodos de MCP que usa el servidor: `initialize`,
//! `ping`, `tools/list` y `tools/call`.

use std::path::Path;

use serde_json::{Value, json};

use crate::Options;
use crate::tools::Tools;

/// Versiones del protocolo MCP que entiende el servidor (la primera es la
/// preferida).
const VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// El servidor: recibe mensajes JSON-RPC y devuelve las respuestas.
pub struct Server {
    tools: Tools,
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

impl Server {
    /// Prepara el servidor para un proyecto.
    pub fn new(options: Options) -> Result<Self, String> {
        Ok(Self {
            tools: Tools::new(options)?,
        })
    }

    /// Carpeta del proyecto.
    pub fn root(&self) -> &Path {
        self.tools.root()
    }

    /// Atiende una línea recibida. Devuelve la respuesta (nada si era una
    /// notificación).
    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        // Algunos clientes de Windows mandan la marca BOM al principio.
        let line = line.trim_start_matches('\u{feff}');
        let message: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => {
                return Some(
                    error(Value::Null, -32700, &format!("JSON no válido: {e}")).to_string(),
                );
            }
        };
        if let Value::Array(batch) = message {
            let replies: Vec<Value> = batch.into_iter().filter_map(|m| self.handle(m)).collect();
            return (!replies.is_empty()).then(|| Value::Array(replies).to_string());
        }
        self.handle(message).map(|v| v.to_string())
    }

    /// Atiende un mensaje.
    pub fn handle(&mut self, message: Value) -> Option<Value> {
        let id = message.get("id").cloned();
        let Some(method) = message.get("method").and_then(Value::as_str) else {
            // Una respuesta del cliente (no le pedimos nada) o un mensaje roto.
            let is_response = message.get("result").is_some() || message.get("error").is_some();
            return id
                .filter(|_| !is_response)
                .map(|id| error(id, -32600, "falta \"method\""));
        };
        let params = message.get("params").cloned().unwrap_or_else(|| json!({}));
        let result = match method {
            "initialize" => Ok(self.initialize(&params)),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": self.tools.list() })),
            "tools/call" => self.tools.call(&params),
            m if m.starts_with("notifications/") => return None,
            _ => Err((-32601, format!("método desconocido: {method}"))),
        };
        // Las notificaciones (sin id) no llevan respuesta.
        let id = id?;
        Some(match result {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err((code, message)) => error(id, code, &message),
        })
    }

    fn initialize(&mut self, params: &Value) -> Value {
        let asked = params.get("protocolVersion").and_then(Value::as_str);
        let version = asked
            .filter(|v| VERSIONS.contains(v))
            .unwrap_or(VERSIONS[0]);
        json!({
            "protocolVersion": version,
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": {
                "name": "motor",
                "title": "Motor (juegos 2D en Python)",
                "version": env!("CARGO_PKG_VERSION"),
            },
            "instructions": self.tools.instructions(),
        })
    }
}
