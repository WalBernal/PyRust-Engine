//! `motor-ide`: las mismas órdenes que `motor`, pero como aplicación de
//! ventana (en Windows no abre una consola). Sin argumentos abre el IDE o,
//! si está junto a un juego exportado, el juego.

#![windows_subsystem = "windows"]

fn main() -> std::process::ExitCode {
    motor_cli::main_window()
}
