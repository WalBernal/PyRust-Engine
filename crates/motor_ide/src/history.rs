//! Deshacer / rehacer con etiquetas legibles de cada cambio para mostrar
//! un historial visible en el HUD.

/// Pila de deshacer/rehacer para cualquier documento clonable.
#[derive(Debug)]
pub struct History<T> {
    undo: Vec<(T, String)>,
    redo: Vec<(T, String)>,
    limit: usize,
}

impl<T: Clone + PartialEq> History<T> {
    /// Historial que recuerda como mucho `limit` pasos.
    pub fn new(limit: usize) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            limit,
        }
    }

    /// Guarda `before` (el estado anterior a un cambio) con etiqueta genérica.
    pub fn record(&mut self, before: T, after: &T) {
        self.record_labeled(before, after, "Cambio");
    }

    /// Guarda `before` con una descripción corta de lo que se hizo (ej. `"Mover entidad"`).
    pub fn record_labeled(&mut self, before: T, after: &T, label: impl Into<String>) {
        if &before == after {
            return;
        }
        self.undo.push((before, label.into()));
        if self.undo.len() > self.limit {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Vuelve al estado anterior. Devuelve `false` si no había nada que deshacer.
    pub fn undo(&mut self, current: &mut T) -> bool {
        let Some((prev, label)) = self.undo.pop() else {
            return false;
        };
        let old = std::mem::replace(current, prev);
        self.redo.push((old, label));
        true
    }

    /// Rehace el último cambio deshecho.
    pub fn redo(&mut self, current: &mut T) -> bool {
        let Some((next, label)) = self.redo.pop() else {
            return false;
        };
        let old = std::mem::replace(current, next);
        self.undo.push((old, label));
        true
    }

    /// Deshace `steps` pasos seguidos. Devuelve cuántos se deshicieron.
    pub fn undo_steps(&mut self, current: &mut T, steps: usize) -> usize {
        let mut done = 0;
        for _ in 0..steps {
            if self.undo(current) {
                done += 1;
            } else {
                break;
            }
        }
        done
    }

    /// Rehace `steps` pasos seguidos. Devuelve cuántos se rehicieron.
    pub fn redo_steps(&mut self, current: &mut T, steps: usize) -> usize {
        let mut done = 0;
        for _ in 0..steps {
            if self.redo(current) {
                done += 1;
            } else {
                break;
            }
        }
        done
    }

    /// Etiquetas de los pasos disponibles para deshacer (la más reciente primero).
    pub fn undo_labels(&self) -> Vec<&str> {
        self.undo.iter().rev().map(|(_, l)| l.as_str()).collect()
    }

    /// Etiquetas de los pasos disponibles para rehacer (la próxima primero).
    pub fn redo_labels(&self) -> Vec<&str> {
        self.redo.iter().rev().map(|(_, l)| l.as_str()).collect()
    }

    /// Número de pasos disponibles para deshacer.
    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    /// ¿Hay algo que deshacer?
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// ¿Hay algo que rehacer?
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deshacer_y_rehacer() {
        let mut h = History::new(2);
        let mut doc = 1;
        for next in [2, 3, 4] {
            let before = doc;
            doc = next;
            h.record(before, &doc);
        }
        h.record(doc, &doc); // sin cambios: no cuenta
        assert!(h.undo(&mut doc));
        assert_eq!(doc, 3);
        assert!(h.undo(&mut doc));
        assert_eq!(doc, 2);
        assert!(!h.undo(&mut doc), "el límite es 2 pasos");
        assert!(h.redo(&mut doc));
        assert_eq!(doc, 3);
        let before = doc;
        doc = 10;
        h.record(before, &doc);
        assert!(
            !h.can_redo(),
            "un cambio nuevo borra lo que se podía rehacer"
        );
    }

    #[test]
    fn historial_con_etiquetas_y_varios_pasos() {
        let mut h = History::new(10);
        let mut doc = 0;
        for (val, label) in [(1, "Añadir objeto"), (2, "Mover objeto"), (3, "Cambiar fondo")] {
            let before = doc;
            doc = val;
            h.record_labeled(before, &doc, label);
        }
        assert_eq!(
            h.undo_labels(),
            vec!["Cambiar fondo", "Mover objeto", "Añadir objeto"]
        );
        assert_eq!(h.undo_steps(&mut doc, 2), 2);
        assert_eq!(doc, 1);
        assert_eq!(h.redo_labels(), vec!["Mover objeto", "Cambiar fondo"]);
        assert_eq!(h.redo_steps(&mut doc, 2), 2);
        assert_eq!(doc, 3);
    }
}
