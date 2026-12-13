//! Logging (mensajes de diagnóstico en la consola).
//!
//! El nivel se controla con la variable de entorno `RUST_LOG`, por ejemplo:
//!
//! ```text
//! $env:RUST_LOG = "debug"            # PowerShell
//! $env:RUST_LOG = "info,wgpu_hal=info"
//! ```

/// Filtro por defecto: `info` para el juego y el motor, y solo avisos de wgpu,
/// que de lo contrario llena la consola.
pub const DEFAULT_FILTER: &str = "info,wgpu_core=warn,wgpu_hal=warn,naga=warn";

/// Inicia el logger con [`DEFAULT_FILTER`]. Llamarla varias veces no tiene efecto.
pub fn init() {
    init_with_filter(DEFAULT_FILTER);
}

/// Inicia el logger con un filtro propio (se ignora si `RUST_LOG` está definida).
pub fn init_with_filter(default_filter: &str) {
    let env = env_logger::Env::default().default_filter_or(default_filter);
    // `try_init` falla si ya había un logger (p. ej. en los tests): no pasa nada.
    let _ = env_logger::Builder::from_env(env)
        .format_timestamp_millis()
        .try_init();
}
