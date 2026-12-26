//! Plantillas por tema para empezar un proyecto: la básica (un personaje que
//! recoge monedas) más los archivos de cada tema, con una `GUIA.md` que
//! explica el concepto y propone retos.

/// Una plantilla.
#[derive(Debug)]
pub struct Template {
    /// Nombre corto (`motor new juego --plantilla movimiento`).
    pub id: &'static str,
    /// Nombre para mostrar.
    pub title: &'static str,
    /// Qué trae, en una línea.
    pub summary: &'static str,
    /// Archivos que añade o sustituye sobre la básica: (ruta, contenido).
    pub files: &'static [(&'static str, &'static [u8])],
}

macro_rules! files {
    ($dir:literal: $($path:literal),* $(,)?) => {
        &[$(($path, include_bytes!(concat!("../plantillas/", $dir, "/", $path)) as &[u8])),*]
    };
}

/// Las plantillas: proyecto en blanco por defecto, luego la demo básica y temas guiados.
pub const TEMPLATES: &[Template] = &[
    Template {
        id: "vacio",
        title: "En blanco",
        summary: "Lienzo vacío sin código ni objetos pre-hechos: empieza tu juego desde cero.",
        files: &[],
    },
    Template {
        id: "basica",
        title: "Demo monedas",
        summary: "Ejemplo listo: un personaje que camina y recoge monedas en un mapa de tiles.",
        files: &[],
    },
    Template {
        id: "movimiento",
        title: "Movimiento",
        summary: "Aceleración, frenado, correr y esquivar (y qué es dt).",
        files: files!("movimiento": "GUIA.md", "scripts/jugador.py", "scripts/juego.py"),
    },
    Template {
        id: "colisiones",
        title: "Colisiones",
        summary: "Llave, puerta y pinchos: on_collision, etiquetas y sensores.",
        files: files!("colisiones":
            "GUIA.md",
            "escenas/principal.json",
            "prefabs/pinchos.json",
            "prefabs/llave.json",
            "prefabs/puerta.json",
            "scripts/jugador.py",
            "scripts/juego.py",
        ),
    },
    Template {
        id: "estados",
        title: "Máquinas de estados",
        summary: "Un limo que duerme, se despierta, te persigue y se cansa.",
        files: files!("estados":
            "GUIA.md",
            "escenas/principal.json",
            "prefabs/limo.json",
            "scripts/limo.py",
        ),
    },
    Template {
        id: "enemigos",
        title: "Enemigos (IA)",
        summary: "Guardias que patrullan, te ven (sin paredes en medio) y te persiguen.",
        files: files!("enemigos":
            "GUIA.md",
            "escenas/principal.json",
            "prefabs/guardia.json",
            "scripts/guardia.py",
            "scripts/jugador.py",
        ),
    },
    Template {
        id: "interfaz",
        title: "Interfaz",
        summary: "Menú principal, marcador con barra de tiempo, pausa y pantallas de fin.",
        files: files!("interfaz":
            "GUIA.md",
            "proyecto.json",
            "escenas/menu.json",
            "scripts/menu.py",
            "scripts/juego.py",
        ),
    },
    Template {
        id: "guardado",
        title: "Guardar partida",
        summary: "Un récord y las partidas jugadas que se guardan entre sesiones.",
        files: files!("guardado": "GUIA.md", "scripts/juego.py"),
    },
];

/// Busca una plantilla por su nombre corto (sin distinguir mayúsculas ni tildes).
pub fn find(id: &str) -> Result<&'static Template, String> {
    let wanted = simplify(id);
    TEMPLATES
        .iter()
        .find(|t| simplify(t.id) == wanted || simplify(t.title) == wanted)
        .ok_or_else(|| {
            let names: Vec<&str> = TEMPLATES.iter().map(|t| t.id).collect();
            format!("no hay ninguna plantilla «{id}». Hay: {}", names.join(", "))
        })
}

fn simplify(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .replace(['á', 'à'], "a")
        .replace('é', "e")
        .replace('í', "i")
        .replace('ó', "o")
        .replace('ú', "u")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plantillas() {
        assert_eq!(find("vacio").unwrap().id, "vacio");
        assert_eq!(find("En blanco").unwrap().id, "vacio");
        assert_eq!(find("Movimiento").unwrap().id, "movimiento");
        assert_eq!(find("basica").unwrap().id, "basica");
        assert!(find("nada").unwrap_err().contains("guardado"));
        for t in TEMPLATES.iter().skip(2) {
            assert!(t.files.iter().any(|(p, _)| *p == "GUIA.md"), "{}", t.id);
        }
    }
}
