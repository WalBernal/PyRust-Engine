//! Modelo editable del tilemap de una escena JSON.
//!
//! Solo se toca `tilemap.leyenda` y `tilemap.filas`; el resto del archivo
//! (entidades, propiedades, otros campos) se conserva tal cual y en su orden.

use serde_json::{Map, Value, json};

/// Celda vacía.
pub const EMPTY: char = '.';

/// Una entrada de la leyenda: qué significa un carácter del mapa.
#[derive(Debug, Clone, PartialEq)]
pub struct LegendEntry {
    /// El carácter que se escribe en las filas.
    pub key: char,
    /// Tile de la hoja de tiles que se dibuja (o ninguno).
    pub tile: Option<u32>,
    /// ¿Bloquea el paso?
    pub solid: bool,
    /// Prefab que se crea en la celda.
    pub prefab: Option<String>,
    /// Otros campos (por ejemplo `componentes`), sin tocar.
    pub extra: Map<String, Value>,
}

impl LegendEntry {
    /// Entrada vacía para `key`.
    pub fn new(key: char) -> Self {
        Self {
            key,
            tile: None,
            solid: false,
            prefab: None,
            extra: Map::new(),
        }
    }

    /// Descripción corta: "tile 2 · sólido · prefab limo".
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        if let Some(t) = self.tile {
            parts.push(format!("tile {t}"));
        }
        if self.solid {
            parts.push("sólido".to_owned());
        }
        if let Some(p) = &self.prefab {
            parts.push(format!("prefab {p}"));
        }
        if !self.extra.is_empty() {
            parts.push("componentes".to_owned());
        }
        if parts.is_empty() {
            "vacío".to_owned()
        } else {
            parts.join(" · ")
        }
    }

    fn to_value(&self) -> Value {
        let mut map = Map::new();
        if let Some(t) = self.tile {
            map.insert("tile".into(), t.into());
        }
        if self.solid {
            map.insert("solido".into(), true.into());
        }
        if let Some(p) = &self.prefab {
            map.insert("prefab".into(), p.clone().into());
        }
        map.extend(self.extra.clone());
        Value::Object(map)
    }
}

/// Escena abierta en el editor de mapas.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneDoc {
    /// El JSON completo (lo que no es el tilemap se guarda tal cual).
    pub value: Value,
    /// ¿La escena tiene un bloque `"tilemap"`? (Si es `false`, es una escena libre de entidades.)
    pub has_tilemap: bool,
    /// Hoja de tiles (`tilemap.imagen`).
    pub image: String,
    /// Tamaño de un tile en la hoja.
    pub tile: [u32; 2],
    /// Leyenda, en el orden del archivo.
    pub legend: Vec<LegendEntry>,
    /// Celdas, por filas (todas del mismo ancho).
    pub rows: Vec<Vec<char>>,
}

impl SceneDoc {
    /// Interpreta una escena (con tilemap o libre, solo con entidades).
    pub fn from_value(value: Value) -> Result<Self, String> {
        let Some(tilemap) = value.get("tilemap").and_then(Value::as_object) else {
            return Ok(Self {
                value,
                has_tilemap: false,
                image: String::new(),
                tile: [16, 16],
                legend: Vec::new(),
                rows: vec![vec![EMPTY; 24]; 14],
            });
        };
        let image = tilemap
            .get("imagen")
            .and_then(Value::as_str)
            .ok_or("al tilemap le falta \"imagen\"")?
            .to_owned();
        let tile = match tilemap.get("tile").and_then(Value::as_array) {
            Some(a) if a.len() == 2 => [
                a[0].as_u64().unwrap_or(16) as u32,
                a[1].as_u64().unwrap_or(16) as u32,
            ],
            _ => return Err("al tilemap le falta \"tile\": [ancho, alto]".to_owned()),
        };
        let mut legend = Vec::new();
        if let Some(map) = tilemap.get("leyenda").and_then(Value::as_object) {
            for (k, v) in map {
                let mut chars = k.chars();
                let (Some(key), None) = (chars.next(), chars.next()) else {
                    return Err(format!(
                        "la clave de la leyenda '{k}' debe ser un solo carácter"
                    ));
                };
                let mut extra = v.as_object().cloned().unwrap_or_default();
                let tile = extra
                    .remove("tile")
                    .and_then(|t| t.as_u64())
                    .map(|t| t as u32);
                let solid = extra
                    .remove("solido")
                    .and_then(|s| s.as_bool())
                    .unwrap_or(false);
                let prefab = extra
                    .remove("prefab")
                    .and_then(|p| p.as_str().map(str::to_owned));
                legend.push(LegendEntry {
                    key,
                    tile,
                    solid,
                    prefab,
                    extra,
                });
            }
        }
        let lines: Vec<&str> = tilemap
            .get("filas")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let width = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
        let rows = lines
            .iter()
            .map(|l| {
                let mut row: Vec<char> = l.chars().collect();
                row.resize(width, EMPTY);
                row
            })
            .collect();
        Ok(Self {
            value,
            has_tilemap: true,
            image,
            tile,
            legend,
            rows,
        })
    }

    /// Escena nueva con un mapa vacío rodeado de muro (`#`, tile 0, sólido).
    pub fn new_scene(name: &str, image: &str, tile: [u32; 2], width: usize, height: usize) -> Self {
        let width = width.max(3);
        let height = height.max(3);
        let rows: Vec<String> = (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| {
                        if x == 0 || y == 0 || x == width - 1 || y == height - 1 {
                            '#'
                        } else {
                            EMPTY
                        }
                    })
                    .collect()
            })
            .collect();
        let value = json!({
            "nombre": name,
            "tilemap": {
                "imagen": image,
                "tile": tile,
                "leyenda": { "#": { "tile": 0, "solido": true } },
                "filas": rows,
            },
            "entidades": [],
            "propiedades": {},
        });
        Self::from_value(value).expect("la escena nueva es válida")
    }

    /// Ancho en celdas.
    pub fn width(&self) -> usize {
        self.rows.first().map_or(0, Vec::len)
    }

    /// Alto en celdas.
    pub fn height(&self) -> usize {
        self.rows.len()
    }

    /// Carácter de una celda.
    pub fn get(&self, col: usize, row: usize) -> Option<char> {
        self.rows.get(row).and_then(|r| r.get(col)).copied()
    }

    /// Cambia una celda; devuelve `true` si cambió algo.
    pub fn set(&mut self, col: usize, row: usize, c: char) -> bool {
        match self.rows.get_mut(row).and_then(|r| r.get_mut(col)) {
            Some(cell) if *cell != c => {
                *cell = c;
                true
            }
            _ => false,
        }
    }

    /// Rellena la zona del mismo carácter que la celda (vecinos en cruz).
    pub fn fill(&mut self, col: usize, row: usize, c: char) {
        let Some(target) = self.get(col, row) else {
            return;
        };
        if target == c {
            return;
        }
        let mut stack = vec![(col, row)];
        while let Some((x, y)) = stack.pop() {
            if self.get(x, y) != Some(target) {
                continue;
            }
            self.set(x, y, c);
            stack.push((x + 1, y));
            stack.push((x, y + 1));
            if x > 0 {
                stack.push((x - 1, y));
            }
            if y > 0 {
                stack.push((x, y - 1));
            }
        }
    }

    /// Cambia el tamaño del mapa (lo nuevo queda vacío; se recorta por la derecha y abajo).
    pub fn resize(&mut self, width: usize, height: usize) {
        let (width, height) = (width.max(1), height.max(1));
        self.rows.resize(height, vec![EMPTY; width]);
        for row in &mut self.rows {
            row.resize(width, EMPTY);
        }
    }

    /// Entrada de la leyenda de un carácter.
    pub fn entry(&self, key: char) -> Option<&LegendEntry> {
        self.legend.iter().find(|e| e.key == key)
    }

    /// Un carácter que todavía no se usa en la leyenda.
    pub fn free_key(&self) -> char {
        "#=%abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789*+@&$!?"
            .chars()
            .find(|&c| self.entry(c).is_none())
            .unwrap_or('~')
    }

    /// Cambia la letra de una entrada y la de todas sus celdas.
    pub fn rename_key(&mut self, old: char, new: char) -> Result<(), String> {
        if old == new {
            return Ok(());
        }
        if new == EMPTY || new == ' ' {
            return Err("'.' y el espacio son las celdas vacías".to_owned());
        }
        if self.entry(new).is_some() {
            return Err(format!("'{new}' ya está en la leyenda"));
        }
        for e in &mut self.legend {
            if e.key == old {
                e.key = new;
            }
        }
        for c in self.rows.iter_mut().flatten() {
            if *c == old {
                *c = new;
            }
        }
        Ok(())
    }

    /// Quita una entrada de la leyenda y vacía sus celdas.
    pub fn remove_entry(&mut self, key: char) {
        self.legend.retain(|e| e.key != key);
        for c in self.rows.iter_mut().flatten() {
            if *c == key {
                *c = EMPTY;
            }
        }
    }

    /// Caracteres del mapa que no están en la leyenda (el motor daría error).
    pub fn unknown_keys(&self) -> Vec<char> {
        if !self.has_tilemap {
            return Vec::new();
        }
        let mut out = Vec::new();
        for &c in self.rows.iter().flatten() {
            if c != EMPTY && c != ' ' && self.entry(c).is_none() && !out.contains(&c) {
                out.push(c);
            }
        }
        out
    }

    /// Nombre de la escena (`nombre`).
    pub fn name(&self) -> String {
        self.value
            .get("nombre")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    }

    /// Cambia un campo de primer nivel (`nombre`, `fondo`...); `None` lo quita.
    pub fn set_field(&mut self, key: &str, value: Option<Value>) {
        if let Some(map) = self.value.as_object_mut() {
            match value {
                Some(v) => {
                    map.insert(key.to_owned(), v);
                }
                None => {
                    map.shift_remove(key);
                }
            }
        }
    }

    /// Cuántas entidades hay fuera del tilemap.
    pub fn entity_count(&self) -> usize {
        self.value
            .get("entidades")
            .and_then(Value::as_array)
            .map_or(0, Vec::len)
    }

    /// Tamaño de un tile en el mundo (`tilemap.tamano`, o el ancho en píxeles).
    pub fn world_tile(&self) -> f32 {
        self.value
            .pointer("/tilemap/tamano")
            .and_then(Value::as_f64)
            .map_or(self.tile[0] as f32, |t| t as f32)
            .max(0.001)
    }

    /// Las entidades sueltas (fuera del tilemap).
    pub fn entities(&self) -> &[Value] {
        self.value
            .get("entidades")
            .and_then(Value::as_array)
            .map_or(&[], Vec::as_slice)
    }

    fn entities_mut(&mut self) -> Option<&mut Vec<Value>> {
        let map = self.value.as_object_mut()?;
        let list = map
            .entry("entidades")
            .or_insert_with(|| Value::Array(Vec::new()));
        list.as_array_mut()
    }

    /// Una entidad, para cambiarla.
    pub fn entity_mut(&mut self, i: usize) -> Option<&mut Map<String, Value>> {
        self.entities_mut()?.get_mut(i)?.as_object_mut()
    }

    /// Añade una entidad al final y devuelve su índice.
    pub fn add_entity(&mut self, entity: Value) -> usize {
        match self.entities_mut() {
            Some(list) => {
                list.push(entity);
                list.len() - 1
            }
            None => 0,
        }
    }

    /// Quita una entidad.
    pub fn remove_entity(&mut self, i: usize) {
        if let Some(list) = self.entities_mut()
            && i < list.len()
        {
            list.remove(i);
        }
    }

    /// Mueve una entidad a `pos` (coordenadas del mundo, redondeadas a 0,5).
    pub fn set_entity_pos(&mut self, i: usize, pos: [f32; 2]) {
        let round = |v: f32| (v * 2.0).round() / 2.0;
        if let Some(e) = self.entity_mut(i) {
            e.insert("posicion".into(), json!([round(pos[0]), round(pos[1])]));
        }
    }

    /// El JSON completo con la leyenda y las filas actuales.
    pub fn to_value(&self) -> Value {
        let mut value = self.value.clone();
        if self.has_tilemap
            && let Some(tilemap) = value.get_mut("tilemap").and_then(Value::as_object_mut)
        {
            tilemap.insert("imagen".into(), self.image.clone().into());
            tilemap.insert("tile".into(), json!(self.tile));
            let legend: Map<String, Value> = self
                .legend
                .iter()
                .map(|e| (e.key.to_string(), e.to_value()))
                .collect();
            tilemap.insert("leyenda".into(), Value::Object(legend));
            let rows: Vec<Value> = self
                .rows
                .iter()
                .map(|r| Value::from(r.iter().collect::<String>()))
                .collect();
            tilemap.insert("filas".into(), Value::Array(rows));
        }
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> SceneDoc {
        let value: Value = serde_json::from_str(
            r#####"{ "nombre": "Prueba", "fondo": "#000000",
                 "tilemap": { "imagen": "imagenes/t.png", "tile": [16, 16], "capa": -5,
                   "leyenda": { "#": { "tile": 2, "solido": true },
                                "l": { "tile": 0, "prefab": "limo" },
                                "x": { "componentes": { "etiquetas": ["x"] } } },
                   "filas": ["####", "#l.", "####"] },
                 "entidades": [{ "nombre": "juego" }], "propiedades": { "a": 1 } }"#####,
        )
        .unwrap();
        SceneDoc::from_value(value).unwrap()
    }

    #[test]
    fn leer_y_guardar_conserva_lo_demas() {
        let doc = sample();
        assert_eq!((doc.width(), doc.height()), (4, 3));
        assert_eq!(doc.get(3, 1), Some(EMPTY), "las filas cortas se completan");
        assert_eq!(doc.entry('l').unwrap().prefab.as_deref(), Some("limo"));
        assert_eq!(doc.entry('#').unwrap().describe(), "tile 2 · sólido");
        assert!(doc.entry('x').unwrap().extra.contains_key("componentes"));
        assert_eq!(doc.entity_count(), 1);

        let out = doc.to_value();
        let keys: Vec<&String> = out.as_object().unwrap().keys().collect();
        assert_eq!(
            keys,
            ["nombre", "fondo", "tilemap", "entidades", "propiedades"]
        );
        assert_eq!(out["tilemap"]["capa"], -5);
        assert_eq!(out["tilemap"]["filas"][1], "#l..");
        assert_eq!(
            out["tilemap"]["leyenda"]["x"]["componentes"]["etiquetas"][0],
            "x"
        );
        assert_eq!(SceneDoc::from_value(out).unwrap(), {
            let mut d = sample();
            d.value = d.to_value();
            d
        });
    }

    #[test]
    fn entidades_sueltas() {
        let mut doc = sample();
        assert_eq!(doc.world_tile(), 16.0);
        let i = doc.add_entity(json!({ "prefab": "limo" }));
        assert_eq!(i, 1);
        doc.set_entity_pos(i, [10.26, 3.74]);
        assert_eq!(doc.entities()[1]["posicion"], json!([10.5, 3.5]));
        doc.entity_mut(0)
            .unwrap()
            .insert("nombre".into(), "otro".into());
        doc.remove_entity(1);
        assert_eq!(doc.entities(), [json!({ "nombre": "otro" })]);
        // Una escena sin "entidades" la crea al añadir.
        doc.set_field("entidades", None);
        assert!(doc.entities().is_empty());
        doc.add_entity(json!({}));
        assert_eq!(doc.entity_count(), 1);
    }

    #[test]
    fn pintar_rellenar_y_cambiar_tamano() {
        let mut doc = sample();
        assert!(doc.set(2, 1, '#'));
        assert!(!doc.set(2, 1, '#'));
        assert!(!doc.set(99, 1, '#'));
        doc.fill(0, 0, 'l');
        assert_eq!(doc.rows[0], vec!['l'; 4]);
        assert_eq!(doc.get(0, 1), Some('l'), "el muro está conectado");
        assert_eq!(doc.get(3, 1), Some(EMPTY));
        doc.resize(6, 2);
        assert_eq!((doc.width(), doc.height()), (6, 2));
        assert_eq!(doc.get(5, 0), Some(EMPTY));
    }

    #[test]
    fn leyenda_editable() {
        let mut doc = sample();
        assert!(doc.rename_key('l', '.').is_err());
        assert!(doc.rename_key('l', '#').is_err());
        doc.rename_key('l', 'e').unwrap();
        assert_eq!(doc.get(1, 1), Some('e'));
        assert_eq!(doc.free_key(), '=');
        doc.remove_entry('e');
        assert_eq!(doc.get(1, 1), Some(EMPTY));
        doc.set(1, 1, 'z');
        assert_eq!(doc.unknown_keys(), vec!['z']);
        doc.set_field("nombre", Some("Otro".into()));
        doc.set_field("fondo", None);
        assert_eq!(doc.name(), "Otro");
        assert!(doc.to_value().get("fondo").is_none());
    }

    #[test]
    fn escena_nueva() {
        let doc = SceneDoc::new_scene("Nueva", "imagenes/t.png", [16, 16], 5, 4);
        assert_eq!(doc.rows[0], vec!['#'; 5]);
        assert_eq!(doc.rows[1], vec!['#', '.', '.', '.', '#']);
        assert!(doc.entry('#').unwrap().solid);
        assert!(doc.unknown_keys().is_empty());
    }

    #[test]
    fn escena_sin_tilemap() {
        let raw = json!({
            "nombre": "Menú",
            "fondo": "#10121a",
            "entidades": [{ "nombre": "menu", "componentes": { "script": "menu.Menu" } }]
        });
        let mut doc = SceneDoc::from_value(raw).unwrap();
        assert!(!doc.has_tilemap);
        assert_eq!(doc.entity_count(), 1);
        doc.add_entity(json!({ "prefab": "boton", "posicion": [40.0, 20.0] }));
        let out = doc.to_value();
        assert!(out.get("tilemap").is_none());
        assert_eq!(out["entidades"].as_array().unwrap().len(), 2);
    }
}
