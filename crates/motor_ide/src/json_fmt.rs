//! JSON "bonito y compacto" para los archivos que escribe el IDE.
//!
//! Igual que `serde_json::to_string_pretty`, pero lo corto va en una línea
//! (`"tile": [16, 16]`, `"#": { "tile": 2, "solido": true }`) y las filas de
//! un mapa van una por línea, para que el archivo se pueda leer y comparar.

use serde_json::Value;

/// Ancho máximo de una línea con un valor en línea.
const MAX_WIDTH: usize = 100;

/// Convierte a texto (con salto de línea final).
pub fn to_pretty(value: &Value) -> String {
    let mut out = String::new();
    write(value, 0, None, &mut out);
    out.push('\n');
    out
}

fn scalar(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

/// La versión en una sola línea, si el valor es "sencillo" (sin objetos ni
/// listas anidados más allá de listas de escalares).
fn inline(value: &Value, depth: usize) -> Option<String> {
    match value {
        Value::Array(items) => {
            if items.is_empty() {
                return Some("[]".to_owned());
            }
            let parts: Option<Vec<String>> = items
                .iter()
                .map(|v| match v {
                    Value::Array(_) | Value::Object(_) => None,
                    v => Some(scalar(v)),
                })
                .collect();
            Some(format!("[{}]", parts?.join(", ")))
        }
        Value::Object(map) => {
            if map.is_empty() {
                return Some("{}".to_owned());
            }
            if depth > 0 {
                return None;
            }
            let parts: Option<Vec<String>> = map
                .iter()
                .map(|(k, v)| {
                    Some(format!(
                        "{}: {}",
                        scalar(&Value::from(k.as_str())),
                        inline(v, depth + 1)?
                    ))
                })
                .collect();
            Some(format!("{{ {} }}", parts?.join(", ")))
        }
        v => Some(scalar(v)),
    }
}

fn write(value: &Value, indent: usize, key: Option<&str>, out: &mut String) {
    let pad = "  ".repeat(indent);
    let prefix_len = pad.len() + key.map_or(0, |k| k.len() + 4);
    // Las filas de un mapa siempre una por línea; el documento raíz nunca en línea.
    let force_multiline = key == Some("filas") || indent == 0;
    if !force_multiline
        && let Some(s) = inline(value, 0)
        && prefix_len + s.len() <= MAX_WIDTH
    {
        out.push_str(&s);
        return;
    }
    match value {
        Value::Array(items) if !items.is_empty() => {
            out.push_str("[\n");
            for (i, item) in items.iter().enumerate() {
                out.push_str(&pad);
                out.push_str("  ");
                write(item, indent + 1, None, out);
                out.push_str(if i + 1 < items.len() { ",\n" } else { "\n" });
            }
            out.push_str(&pad);
            out.push(']');
        }
        Value::Object(map) if !map.is_empty() => {
            out.push_str("{\n");
            for (i, (k, v)) in map.iter().enumerate() {
                out.push_str(&pad);
                out.push_str("  ");
                out.push_str(&scalar(&Value::from(k.as_str())));
                out.push_str(": ");
                write(v, indent + 1, Some(k), out);
                out.push_str(if i + 1 < map.len() { ",\n" } else { "\n" });
            }
            out.push_str(&pad);
            out.push('}');
        }
        v => out.push_str(&inline(v, 0).unwrap_or_else(|| scalar(v))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compacto_y_legible() {
        let text = r#####"{"nombre":"Nivel","tilemap":{"imagen":"t.png","tile":[16,16],
            "leyenda":{"#":{"tile":2,"solido":true},".":{}},"filas":["#..#","####"]},
            "entidades":[{"nombre":"juego","componentes":{"script":"juego.Juego"}}],
            "propiedades":{}}"#####;
        let value: Value = serde_json::from_str(text).unwrap();
        let pretty = to_pretty(&value);
        let expected = r#####"{
  "nombre": "Nivel",
  "tilemap": {
    "imagen": "t.png",
    "tile": [16, 16],
    "leyenda": {
      "#": { "tile": 2, "solido": true },
      ".": {}
    },
    "filas": [
      "#..#",
      "####"
    ]
  },
  "entidades": [
    {
      "nombre": "juego",
      "componentes": { "script": "juego.Juego" }
    }
  ],
  "propiedades": {}
}
"#####;
        assert_eq!(pretty, expected);
        // Se vuelve a leer igual (y en el mismo orden).
        let again: Value = serde_json::from_str(&pretty).unwrap();
        assert_eq!(again, value);
        assert_eq!(to_pretty(&again), pretty);
    }
}
