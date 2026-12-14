//! Scripting en Python para Motor.
//!
//! Un juego en Python es una carpeta con `proyecto.json`, escenas y prefabs en
//! JSON, y scripts: clases que heredan de `motor.Script` y se asignan a las
//! entidades con el componente `"script"`:
//!
//! ```python
//! from motor import Script, Input
//!
//! class Jugador(Script):
//!     velocidad = 120.0
//!
//!     def on_update(self, dt):
//!         self.position += Input.vector() * self.velocidad * dt
//! ```
//!
//! El intérprete de Python va **embebido** en el ejecutable (PyO3): el motor
//! controla el bucle y llama a los scripts en cada evento. Las funciones que
//! Python usa (`Input`, `Draw`, `Entity.position`...) leen y escriben el
//! contexto del cuadro actual, que el motor les presta solo mientras dura la
//! llamada (ver [`state`](crate::state)).

mod api;
mod check;
mod color;
mod entity;
mod host;
mod inspect;
mod keys;
mod module;
mod project;
mod runtime;
mod state;
mod vec2;
mod watchdog;

pub use check::{SyntaxIssue, check_syntax};
pub use host::{MOTOR_PY, PythonGame, init_python};
pub use inspect::{EntityInfo, capture_prints, entities, key_codes, take_prints};
pub use project::{
    AssistantMode, CameraDef, Classroom, PROJECT_FILE, Project, ProjectError, run_project,
    run_project_with,
};
pub use runtime::{PythonRuntime, python_runtime};

/// Stub de tipos (`motor.pyi`) para el autocompletado en VS Code y para que
/// los asistentes de IA conozcan la API exacta.
pub const STUB: &str = include_str!("motor.pyi");

#[cfg(test)]
mod tests;
