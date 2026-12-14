//! Operaciones sobre escenas, las mismas que hace el editor de mapas del IDE:
//! pintar celdas, cambiar la leyenda y colocar, mover o quitar entidades.
//!
//! Cada función cambia el JSON de la escena en memoria y devuelve un resumen;
//! quien la llama se encarga de guardarlo (con el registro de cambios).

use motor_ide::tilemap::{EMPTY, LegendEntry, SceneDoc};
use serde_json::{Map, Value, json};

fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str)
}

fn arg_usize(v: &Value, key: &str) -> Result<usize, String> {
    v.get(key)
        .and_then(Value::as_u64)
        .map(|n| n as usize)
        .ok_or_else(|| format!("falta «{key}» (un número entero desde 0)"))
}

fn one_char(s: &str, what: &str) -> Result<char, String> {
    let mut chars = s.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Ok(c),
        _ => Err(format!("{what} debe ser un solo carácter, no «{s}»")),
    }
}

fn doc(value: &Value) -> Result<SceneDoc, String> {
    SceneDoc::from_value(value.clone())
        .map_err(|e| format!("{e}: esta escena no tiene un mapa que pintar"))
}

/// Centro de una celda en coordenadas del mundo.
fn cell_center(doc: &SceneDoc, col: usize, row: usize) -> [f32; 2] {
    let ts = doc.world_tile();
    [
        (col as f32 + 0.5) * ts,
        (doc.height() as f32 - 1.0 - row as f32 + 0.5) * ts,
    ]
}

/// Celda que contiene un punto del mundo (si cae dentro del mapa).
fn cell_of(doc: &SceneDoc, pos: [f32; 2]) -> Option<(usize, usize)> {
    let ts = doc.world_tile();
    let col = (pos[0] / ts).floor();
    let from_bottom = (pos[1] / ts).floor();
    let row = doc.height() as f32 - 1.0 - from_bottom;
    (col >= 0.0 && row >= 0.0 && (col as usize) < doc.width() && (row as usize) < doc.height())
        .then_some((col as usize, row as usize))
}

fn entities(value: &Value) -> &[Value] {
    value
        .get("entidades")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn entities_mut(value: &mut Value) -> Result<&mut Vec<Value>, String> {
    value
        .as_object_mut()
        .ok_or("la escena no es un objeto JSON")?
        .entry("entidades")
        .or_insert_with(|| Value::Array(Vec::new()))
        .as_array_mut()
        .ok_or_else(|| "\"entidades\" debe ser una lista".to_owned())
}

fn entity_label(e: &Value) -> String {
    let name = e.get("nombre").and_then(Value::as_str);
    let prefab = e.get("prefab").and_then(Value::as_str);
    match (name, prefab) {
        (Some(n), Some(p)) => format!("{n} (prefab {p})"),
        (Some(n), None) => n.to_owned(),
        (None, Some(p)) => format!("prefab {p}"),
        (None, None) => "(sin nombre)".to_owned(),
    }
}

/// Descripción de una escena para el agente: leyenda, mapa con reglas para
/// contar filas y columnas, y entidades.
pub fn describe(rel: &str, value: &Value, start_scene: &str) -> String {
    let mut out = String::new();
    let name = value.get("nombre").and_then(Value::as_str).unwrap_or("");
    let start = if rel == start_scene {
        " (escena inicial)"
    } else {
        ""
    };
    match SceneDoc::from_value(value.clone()) {
        Ok(doc) => {
            let (w, h) = (doc.width(), doc.height());
            let ts = doc.world_tile();
            out.push_str(&format!(
                "{rel}{start} — «{name}»: mapa de {w}×{h} celdas; cada celda mide {ts} unidades \
                 (hoja de tiles {}, tiles de {}×{} px).\n",
                doc.image, doc.tile[0], doc.tile[1]
            ));
            out.push_str(&format!(
                "Coordenadas: x crece a la derecha e y hacia arriba; (0, 0) es la esquina inferior \
                 izquierda del mapa. Las filas se cuentan desde arriba (fila 0 = la de arriba) y las \
                 columnas desde la izquierda. Centro de la celda (col, fila) = ((col + 0.5) × {ts}, \
                 ({} − fila + 0.5) × {ts}).\n",
                h - 1
            ));
            out.push_str("\nLeyenda ('.' y ' ' son celdas vacías):\n");
            for e in &doc.legend {
                out.push_str(&format!("  '{}'  {}\n", e.key, e.describe()));
            }
            let unknown = doc.unknown_keys();
            if !unknown.is_empty() {
                out.push_str(&format!(
                    "  ⚠ en el mapa hay letras sin leyenda: {:?}\n",
                    unknown
                ));
            }
            out.push_str("\nMapa:\n");
            if w >= 10 {
                let tens: String = (0..w)
                    .map(|c| {
                        if c % 10 == 0 {
                            char::from_digit((c / 10 % 10) as u32, 10).unwrap_or(' ')
                        } else {
                            ' '
                        }
                    })
                    .collect();
                out.push_str(&format!("       {tens}\n"));
            }
            let units: String = (0..w)
                .map(|c| char::from_digit((c % 10) as u32, 10).unwrap_or(' '))
                .collect();
            out.push_str(&format!("       {units}\n"));
            for (r, row) in doc.rows.iter().enumerate() {
                out.push_str(&format!("  {r:>3}  {}\n", row.iter().collect::<String>()));
            }
            describe_entities(&mut out, value, Some(&doc));
        }
        Err(_) => {
            out.push_str(&format!("{rel}{start} — «{name}» (sin mapa de tiles).\n"));
            describe_entities(&mut out, value, None);
        }
    }
    let others: Vec<&String> = value
        .as_object()
        .map(|m| {
            m.keys()
                .filter(|k| !["nombre", "tilemap", "entidades"].contains(&k.as_str()))
                .collect()
        })
        .unwrap_or_default();
    if !others.is_empty() {
        out.push_str("\nOtros campos de la escena: ");
        for k in others {
            out.push_str(&format!("\"{k}\": {}  ", value[k]));
        }
        out.push('\n');
    }
    out
}

fn describe_entities(out: &mut String, value: &Value, doc: Option<&SceneDoc>) {
    let list = entities(value);
    out.push_str(&format!(
        "\nEntidades sueltas ({}; las de la leyenda se crean en sus celdas):\n",
        list.len()
    ));
    for (i, e) in list.iter().enumerate() {
        let mut line = format!("  [{i}] {}", entity_label(e));
        if let Some(pos) = e.get("posicion").and_then(Value::as_array)
            && let (Some(x), Some(y)) = (
                pos.first().and_then(Value::as_f64),
                pos.get(1).and_then(Value::as_f64),
            )
        {
            line.push_str(&format!(" en ({x}, {y})"));
            if let Some((c, r)) = doc.and_then(|d| cell_of(d, [x as f32, y as f32])) {
                line.push_str(&format!(", celda (col {c}, fila {r})"));
            }
        }
        if let Some(comps) = e.get("componentes").and_then(Value::as_object)
            && !comps.is_empty()
        {
            line.push_str(&format!(" · componentes: {}", Value::Object(comps.clone())));
        }
        out.push_str(&line);
        out.push('\n');
    }
}

/// `pintar_mapa`: celdas sueltas, rectángulos o filas enteras.
pub fn paint(value: &mut Value, args: &Value) -> Result<String, String> {
    let mut doc = doc(value)?;
    let (w, h) = (doc.width(), doc.height());
    let check_key = |doc: &SceneDoc, c: char| {
        if c == EMPTY || c == ' ' || doc.entry(c).is_some() {
            Ok(())
        } else {
            Err(format!(
                "la letra '{c}' no está en la leyenda. Añádela antes con editar_leyenda o usa una de: {}",
                doc.legend
                    .iter()
                    .map(|e| format!("'{}'", e.key))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        }
    };
    let mut changed = 0;
    if let Some(rows) = args.get("filas").and_then(Value::as_array) {
        let rows: Vec<Vec<char>> = rows
            .iter()
            .map(|r| {
                r.as_str()
                    .map(|s| s.chars().collect())
                    .ok_or("cada fila debe ser un texto")
            })
            .collect::<Result<_, _>>()?;
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        if rows.is_empty() || width == 0 {
            return Err("\"filas\" no puede estar vacío".to_owned());
        }
        for &c in rows.iter().flatten() {
            check_key(&doc, c)?;
        }
        doc.rows = rows
            .into_iter()
            .map(|mut r| {
                r.resize(width, EMPTY);
                r
            })
            .collect();
        changed += 1;
    }
    for cell in args
        .get("celdas")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let (col, row) = (arg_usize(cell, "col")?, arg_usize(cell, "fila")?);
        let c = one_char(
            arg_str(cell, "letra").ok_or("cada celda necesita «letra»")?,
            "«letra»",
        )?;
        check_key(&doc, c)?;
        if col >= doc.width() || row >= doc.height() {
            return Err(format!(
                "la celda (col {col}, fila {row}) está fuera del mapa ({w}×{h})"
            ));
        }
        changed += usize::from(doc.set(col, row, c));
    }
    for rect in args
        .get("rectangulos")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let (col, row) = (arg_usize(rect, "col")?, arg_usize(rect, "fila")?);
        let (rw, rh) = (arg_usize(rect, "ancho")?, arg_usize(rect, "alto")?);
        let c = one_char(
            arg_str(rect, "letra").ok_or("cada rectángulo necesita «letra»")?,
            "«letra»",
        )?;
        check_key(&doc, c)?;
        let hollow = rect
            .get("solo_borde")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        for r in row..(row + rh).min(doc.height()) {
            for x in col..(col + rw).min(doc.width()) {
                let border = r == row || r + 1 == row + rh || x == col || x + 1 == col + rw;
                if !hollow || border {
                    changed += usize::from(doc.set(x, r, c));
                }
            }
        }
    }
    if let Some(size) = args.get("tamano").and_then(Value::as_array) {
        let nw = size
            .first()
            .and_then(Value::as_u64)
            .ok_or("«tamano» es [ancho, alto]")? as usize;
        let nh = size
            .get(1)
            .and_then(Value::as_u64)
            .ok_or("«tamano» es [ancho, alto]")? as usize;
        doc.resize(nw.clamp(1, 1000), nh.clamp(1, 1000));
        changed += 1;
    }
    if changed == 0 {
        return Err("no se cambió nada: pasa «celdas», «rectangulos», «filas» o «tamano» (y que sean distintas de lo que ya hay)".to_owned());
    }
    *value = doc.to_value();
    Ok(format!(
        "mapa pintado ({changed} cambio(s); ahora {}×{})",
        doc.width(),
        doc.height()
    ))
}

/// `editar_leyenda`: crea o cambia lo que significa una letra (o la quita).
pub fn legend(value: &mut Value, args: &Value) -> Result<String, String> {
    let mut doc = doc(value)?;
    let key = one_char(arg_str(args, "letra").ok_or("falta «letra»")?, "«letra»")?;
    if key == EMPTY || key == ' ' {
        return Err("'.' y el espacio son las celdas vacías: elige otra letra".to_owned());
    }
    if args.get("quitar").and_then(Value::as_bool).unwrap_or(false) {
        if doc.entry(key).is_none() {
            return Err(format!("'{key}' no está en la leyenda"));
        }
        doc.remove_entry(key);
        *value = doc.to_value();
        return Ok(format!(
            "'{key}' quitada de la leyenda (sus celdas quedan vacías)"
        ));
    }
    let is_new = doc.entry(key).is_none();
    if is_new {
        doc.legend.push(LegendEntry::new(key));
    }
    let entry = doc
        .legend
        .iter_mut()
        .find(|e| e.key == key)
        .ok_or("no se encontró la letra")?;
    match args.get("tile") {
        Some(Value::Null) => entry.tile = None,
        Some(t) => {
            entry.tile = Some(
                t.as_u64()
                    .ok_or("«tile» es el número del tile en la hoja (o null)")?
                    as u32,
            )
        }
        None => {}
    }
    if let Some(s) = args.get("solido").and_then(Value::as_bool) {
        entry.solid = s;
    }
    match args.get("prefab") {
        Some(Value::Null) => entry.prefab = None,
        Some(Value::String(p)) if p.is_empty() => entry.prefab = None,
        Some(Value::String(p)) => entry.prefab = Some(p.clone()),
        Some(_) => return Err("«prefab» es el nombre de un prefab (o null)".to_owned()),
        None => {}
    }
    match args.get("componentes") {
        Some(Value::Object(c)) => {
            entry
                .extra
                .insert("componentes".into(), Value::Object(c.clone()));
        }
        Some(Value::Null) => {
            entry.extra.shift_remove("componentes");
        }
        _ => {}
    }
    let described = entry.describe();
    *value = doc.to_value();
    Ok(format!(
        "{} '{key}': {described}",
        if is_new { "nueva entrada" } else { "entrada" }
    ))
}

/// Posición pedida con «posicion» [x, y] o con «celda» [col, fila].
fn wanted_position(value: &Value, args: &Value) -> Result<Option<[f32; 2]>, String> {
    if let Some(cell) = args.get("celda").and_then(Value::as_array) {
        let doc = doc(value)?;
        let col = cell
            .first()
            .and_then(Value::as_u64)
            .ok_or("«celda» es [col, fila]")? as usize;
        let row = cell
            .get(1)
            .and_then(Value::as_u64)
            .ok_or("«celda» es [col, fila]")? as usize;
        if col >= doc.width() || row >= doc.height() {
            return Err(format!(
                "la celda (col {col}, fila {row}) está fuera del mapa ({}×{})",
                doc.width(),
                doc.height()
            ));
        }
        return Ok(Some(cell_center(&doc, col, row)));
    }
    if let Some(pos) = args.get("posicion").and_then(Value::as_array) {
        let x = pos
            .first()
            .and_then(Value::as_f64)
            .ok_or("«posicion» es [x, y]")? as f32;
        let y = pos
            .get(1)
            .and_then(Value::as_f64)
            .ok_or("«posicion» es [x, y]")? as f32;
        return Ok(Some([x, y]));
    }
    Ok(None)
}

fn round_pos(p: [f32; 2]) -> Value {
    let r = |v: f32| f64::from((v * 2.0).round() / 2.0);
    json!([r(p[0]), r(p[1])])
}

/// Mezcla componentes: un objeto se mezcla con el que había (un campo `null`
/// se quita); cualquier otro valor lo sustituye; `null` quita el componente.
fn merge_components(target: &mut Map<String, Value>, changes: &Map<String, Value>) {
    for (name, change) in changes {
        match (target.get_mut(name), change) {
            (_, Value::Null) => {
                target.shift_remove(name);
            }
            (Some(Value::Object(old)), Value::Object(new)) => {
                for (k, v) in new {
                    if v.is_null() {
                        old.shift_remove(k);
                    } else {
                        old.insert(k.clone(), v.clone());
                    }
                }
            }
            _ => {
                target.insert(name.clone(), change.clone());
            }
        }
    }
}

fn script_component(args: &Value) -> Option<Value> {
    let class = arg_str(args, "script")?;
    match args.get("campos").and_then(Value::as_object) {
        Some(fields) if !fields.is_empty() => {
            let mut map = Map::new();
            map.insert("clase".into(), class.into());
            map.extend(fields.clone());
            Some(Value::Object(map))
        }
        _ => Some(class.into()),
    }
}

/// `colocar_entidad`: añade una entidad suelta.
pub fn place(value: &mut Value, args: &Value) -> Result<String, String> {
    let mut entity = Map::new();
    if let Some(p) = arg_str(args, "prefab") {
        entity.insert("prefab".into(), p.into());
    }
    if let Some(n) = arg_str(args, "nombre") {
        entity.insert("nombre".into(), n.into());
    }
    if let Some(pos) = wanted_position(value, args)? {
        entity.insert("posicion".into(), round_pos(pos));
    }
    let mut comps = Map::new();
    if let Some(c) = args.get("componentes") {
        let c = c.as_object().ok_or("«componentes» debe ser un objeto")?;
        merge_components(&mut comps, c);
    }
    if let Some(s) = script_component(args) {
        comps.insert("script".into(), s);
    }
    if !comps.is_empty() {
        entity.insert("componentes".into(), Value::Object(comps));
    }
    if entity.is_empty() {
        return Err("indica al menos «prefab», «nombre», «componentes» o «script»".to_owned());
    }
    let entity = Value::Object(entity);
    let label = entity_label(&entity);
    let pos = entity.get("posicion").cloned();
    let list = entities_mut(value)?;
    list.push(entity);
    let index = list.len() - 1;
    Ok(match pos {
        Some(p) => format!("entidad [{index}] {label} colocada en ({}, {})", p[0], p[1]),
        None => format!("entidad [{index}] {label} añadida"),
    })
}

/// Índice de la entidad pedida en «entidad» (número o nombre).
fn find_entity(value: &Value, args: &Value) -> Result<usize, String> {
    let list = entities(value);
    match args.get("entidad") {
        Some(Value::Number(n)) => {
            let i = n
                .as_u64()
                .ok_or("«entidad» es un índice desde 0 o un nombre")? as usize;
            if i < list.len() {
                Ok(i)
            } else {
                Err(format!(
                    "no hay entidad [{i}]: la escena tiene {} entidades sueltas",
                    list.len()
                ))
            }
        }
        Some(Value::String(name)) => {
            let found: Vec<usize> = list
                .iter()
                .enumerate()
                .filter(|(_, e)| e.get("nombre").and_then(Value::as_str) == Some(name))
                .map(|(i, _)| i)
                .collect();
            match found.as_slice() {
                [i] => Ok(*i),
                [] => Err(format!(
                    "ninguna entidad suelta se llama «{name}» (mira ver_escena)"
                )),
                _ => Err(format!(
                    "hay {} entidades llamadas «{name}»: usa su índice {found:?}",
                    found.len()
                )),
            }
        }
        _ => Err("falta «entidad»: su índice (de ver_escena) o su nombre".to_owned()),
    }
}

/// `editar_entidad`: cambia nombre, posición o componentes.
pub fn edit(value: &mut Value, args: &Value) -> Result<String, String> {
    let i = find_entity(value, args)?;
    let pos = wanted_position(value, args)?;
    let list = entities_mut(value)?;
    let entity = list[i]
        .as_object_mut()
        .ok_or("la entidad no es un objeto JSON")?;
    let mut what = Vec::new();
    match args.get("nombre") {
        Some(Value::String(n)) => {
            entity.insert("nombre".into(), n.clone().into());
            what.push("nombre");
        }
        Some(Value::Null) => {
            entity.shift_remove("nombre");
            what.push("nombre");
        }
        _ => {}
    }
    if let Some(p) = pos {
        entity.insert("posicion".into(), round_pos(p));
        what.push("posición");
    }
    match args.get("prefab") {
        Some(Value::String(p)) => {
            entity.insert("prefab".into(), p.clone().into());
            what.push("prefab");
        }
        Some(Value::Null) => {
            entity.shift_remove("prefab");
            what.push("prefab");
        }
        _ => {}
    }
    let mut changes = args
        .get("componentes")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if let Some(s) = script_component(args) {
        changes.insert("script".into(), s);
    }
    if !changes.is_empty() {
        let comps = entity
            .entry("componentes")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or("«componentes» de la entidad no es un objeto")?;
        merge_components(comps, &changes);
        if comps.is_empty() {
            entity.shift_remove("componentes");
        }
        what.push("componentes");
    }
    if what.is_empty() {
        return Err("no se cambió nada: pasa «nombre», «posicion», «celda», «prefab», «componentes» o «script»".to_owned());
    }
    let label = entity_label(&list[i]);
    Ok(format!(
        "entidad [{i}] {label}: cambiado {}",
        what.join(", ")
    ))
}

/// `quitar_entidad`.
pub fn remove(value: &mut Value, args: &Value) -> Result<String, String> {
    let i = find_entity(value, args)?;
    let list = entities_mut(value)?;
    let label = entity_label(&list[i]);
    list.remove(i);
    Ok(format!(
        "entidad [{i}] {label} quitada (las siguientes bajan un índice)"
    ))
}

/// `crear_escena`: una escena nueva con un mapa vacío rodeado de muro.
pub fn new_scene(args: &Value, default_image: Option<&str>) -> Result<Value, String> {
    let name = arg_str(args, "nombre").unwrap_or("Escena nueva");
    let image = arg_str(args, "imagen")
        .or(default_image)
        .ok_or("falta «imagen»: la hoja de tiles (por ejemplo \"imagenes/tiles.png\")")?;
    let tile = match args.get("tile").and_then(Value::as_array) {
        Some(t) => [
            t.first().and_then(Value::as_u64).unwrap_or(16) as u32,
            t.get(1).and_then(Value::as_u64).unwrap_or(16) as u32,
        ],
        None => [16, 16],
    };
    let w = args
        .get("ancho")
        .and_then(Value::as_u64)
        .unwrap_or(20)
        .clamp(3, 1000) as usize;
    let h = args
        .get("alto")
        .and_then(Value::as_u64)
        .unwrap_or(12)
        .clamp(3, 1000) as usize;
    Ok(SceneDoc::new_scene(name, image, tile, w, h).to_value())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> Value {
        json!({
            "nombre": "Prueba",
            "tilemap": { "imagen": "imagenes/t.png", "tile": [16, 16],
                         "leyenda": { "#": { "tile": 1, "solido": true } },
                         "filas": ["#####", "#...#", "#####"] },
            "entidades": [{ "nombre": "juego", "componentes": { "script": "juego.Juego" } }]
        })
    }

    #[test]
    fn pintar_y_leyenda() {
        let mut v = scene();
        assert!(
            paint(
                &mut v,
                &json!({ "celdas": [{ "col": 1, "fila": 1, "letra": "x" }] })
            )
            .unwrap_err()
            .contains("no está en la leyenda")
        );
        legend(&mut v, &json!({ "letra": "x", "tile": 3, "solido": true })).unwrap();
        paint(&mut v, &json!({ "celdas": [{ "col": 1, "fila": 1, "letra": "x" }],
                               "rectangulos": [{ "col": 2, "fila": 1, "ancho": 2, "alto": 1, "letra": "x" }] })).unwrap();
        assert_eq!(v["tilemap"]["filas"][1], "#xxx#");
        assert!(
            paint(
                &mut v,
                &json!({ "celdas": [{ "col": 9, "fila": 0, "letra": "#" }] })
            )
            .is_err()
        );
        legend(&mut v, &json!({ "letra": "x", "quitar": true })).unwrap();
        assert_eq!(v["tilemap"]["filas"][1], "#...#");
        let text = describe("escenas/a.json", &v, "escenas/a.json");
        assert!(
            text.contains("5×3 celdas") && text.contains("    1  #...#"),
            "{text}"
        );
    }

    #[test]
    fn colocar_editar_y_quitar_entidades() {
        let mut v = scene();
        // Celda (col 3, fila 1) en un mapa de 3 filas: centro (56, 24).
        let msg = place(&mut v, &json!({ "nombre": "guardia", "celda": [3, 1], "script": "guardia.Guardia",
                                         "campos": { "velocidad": 40 },
                                         "componentes": { "sprite": { "color": "#ff0000", "tamano": [12, 12] } } })).unwrap();
        assert!(msg.contains("[1]") && msg.contains("(56.0, 24.0)"), "{msg}");
        assert_eq!(
            v["entidades"][1]["componentes"]["script"],
            json!({ "clase": "guardia.Guardia", "velocidad": 40 })
        );
        edit(&mut v, &json!({ "entidad": "guardia", "posicion": [10.2, 20],
                              "componentes": { "sprite": { "color": "#00ff00" }, "etiquetas": ["enemigo"] } })).unwrap();
        let e = &v["entidades"][1];
        assert_eq!(e["posicion"], json!([10.0, 20.0]));
        assert_eq!(
            e["componentes"]["sprite"],
            json!({ "color": "#00ff00", "tamano": [12, 12] })
        );
        assert_eq!(e["componentes"]["etiquetas"], json!(["enemigo"]));
        edit(
            &mut v,
            &json!({ "entidad": 1, "componentes": { "etiquetas": null } }),
        )
        .unwrap();
        assert!(v["entidades"][1]["componentes"].get("etiquetas").is_none());
        assert!(edit(&mut v, &json!({ "entidad": "nadie", "nombre": "x" })).is_err());
        let text = describe("escenas/a.json", &v, "");
        assert!(
            text.contains("[1] guardia en (10, 20), celda (col 0, fila 1)"),
            "{text}"
        );
        remove(&mut v, &json!({ "entidad": "guardia" })).unwrap();
        assert_eq!(entities(&v).len(), 1);
        let new = new_scene(
            &json!({ "nombre": "N", "ancho": 4, "alto": 3 }),
            Some("imagenes/t.png"),
        )
        .unwrap();
        assert_eq!(new["tilemap"]["filas"], json!(["####", "#..#", "####"]));
    }
}
