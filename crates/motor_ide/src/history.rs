//! Deshacer / rehacer guardando copias completas (los documentos son pequeños).

/// Pila de deshacer/rehacer para cualquier documento clonable.
#[derive(Debug)]
pub struct History<T> {
    undo: Vec<T>,
    redo: Vec<T>,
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

    /// Guarda `before` (el estado anterior a un cambio). Si nada cambió, no hace nada.
    pub fn record(&mut self, before: T, after: &T) {
        if &before == after {
            return;
        }
        self.undo.push(before);
        if self.undo.len() > self.limit {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Vuelve al estado anterior. Devuelve `false` si no había nada que deshacer.
    pub fn undo(&mut self, current: &mut T) -> bool {
        let Some(prev) = self.undo.pop() else {
            return false;
        };
        self.redo.push(std::mem::replace(current, prev));
        true
    }

    /// Rehace el último cambio deshecho.
    pub fn redo(&mut self, current: &mut T) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.undo.push(std::mem::replace(current, next));
        true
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
}
