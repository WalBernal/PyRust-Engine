//! # Plataformas (Etapa 2)
//!
//! Un juego de plataformas cuyos niveles, personajes y objetos están en
//! archivos JSON dentro de `assets/`. Muestra:
//!
//! - **ECS**: el mundo es una lista de entidades con componentes (`ctx.world`).
//! - **Escenas y prefabs**: `assets/niveles/*.json` y `assets/prefabs/*.json`.
//! - **Física**: suelo de tiles, personaje cinemático y sensores (`ctx.physics`).
//! - **Audio**: efectos y música (`ctx.audio`).
//! - **Recarga en caliente**: edita y guarda un nivel o una imagen con el
//!   juego abierto y verás el cambio al instante.
//!
//! Controles: ←/→ o A/D moverse · Espacio/↑/W saltar · R reiniciar el nivel ·
//! M música · Esc salir.
//!
//! Variables de entorno: `PLATAFORMAS_NIVEL=2` empieza en otro nivel y
//! `PLATAFORMAS_DEMO=1` hace que el personaje juegue solo.

use motor::prelude::*;
use motor::serde::Deserialize;

const NIVELES: [&str; 3] = [
    "niveles/nivel1.json",
    "niveles/nivel2.json",
    "niveles/nivel3.json",
];
const VIDAS: u32 = 3;

// Sensaciones del salto (en unidades del mundo: 1 tile = 16).
const GRAVEDAD: f32 = -1500.0;
const VEL_CORRER: f32 = 130.0;
const ACEL_SUELO: f32 = 1400.0;
const ACEL_AIRE: f32 = 900.0;
const VEL_SALTO: f32 = 420.0;
const VEL_CAIDA_MAX: f32 = 520.0;
const REBOTE_PISOTON: f32 = 300.0;
/// Margen para saltar justo después de salir de un borde.
const COYOTE: f32 = 0.10;
/// Margen para pulsar salto un poco antes de tocar el suelo.
const BUFFER_SALTO: f32 = 0.12;
const INVULNERABLE: f32 = 1.5;

/// Componente propio: enemigo que camina de un lado a otro.
/// Se usa en `prefabs/babosa.json` como `"patrulla": { "velocidad": 28 }`.
#[derive(Debug, Deserialize)]
#[serde(crate = "motor::serde", deny_unknown_fields)]
struct Patrulla {
    velocidad: f32,
    #[serde(default = "izquierda")]
    direccion: f32,
}

fn izquierda() -> f32 {
    -1.0
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Estado {
    Jugando,
    /// Tras recibir daño, segundos que faltan para reaparecer.
    Herido(f32),
    /// Nivel superado, segundos que faltan para pasar al siguiente.
    NivelSuperado(f32),
    Victoria,
    GameOver,
}

#[derive(Default)]
struct Sonidos {
    salto: Option<SoundId>,
    moneda: Option<SoundId>,
    golpe: Option<SoundId>,
    pisoton: Option<SoundId>,
    victoria: Option<SoundId>,
    musica: Option<SoundId>,
}

struct Plataformas {
    nivel: usize,
    escena: LoadedScene,
    jugador: Option<Entity>,
    inicio: Vec2,
    estado: Estado,
    vidas: u32,
    monedas: u32,
    monedas_nivel: u32,
    monedas_nivel_total: u32,
    coyote: f32,
    buffer_salto: f32,
    salto_mantenido: bool,
    invulnerable: f32,
    sonidos: Sonidos,
    musica_activa: bool,
    cielo: Option<TextureId>,
    colinas: Option<TextureId>,
    tinte: Color,
    error: Option<String>,
    demo: bool,
    demo_tiempo: f32,
}

impl Plataformas {
    fn new() -> Self {
        let nivel = std::env::var("PLATAFORMAS_NIVEL")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .map_or(0, |n| n.clamp(1, NIVELES.len()) - 1);
        Self {
            nivel,
            escena: LoadedScene::default(),
            jugador: None,
            inicio: Vec2::ZERO,
            estado: Estado::Jugando,
            vidas: VIDAS,
            monedas: 0,
            monedas_nivel: 0,
            monedas_nivel_total: 0,
            coyote: 0.0,
            buffer_salto: 0.0,
            salto_mantenido: false,
            invulnerable: 0.0,
            sonidos: Sonidos::default(),
            musica_activa: true,
            cielo: None,
            colinas: None,
            tinte: Color::WHITE,
            error: None,
            demo: std::env::var_os("PLATAFORMAS_DEMO").is_some(),
            demo_tiempo: 0.0,
        }
    }

    /// Borra el mundo y carga el nivel actual desde su archivo JSON.
    fn cargar_nivel(&mut self, ctx: &mut Context) {
        ctx.clear_world();
        let ruta = NIVELES[self.nivel];
        let escena = match ctx.load_scene(ruta) {
            Ok(escena) => escena,
            Err(e) => {
                // Un error en el JSON no cierra el juego: se muestra en pantalla
                // y se vuelve a intentar al guardar el archivo corregido.
                log::error!("{e}");
                self.error = Some(e.to_string());
                self.jugador = None;
                return;
            }
        };
        self.error = None;
        self.jugador = escena.get("jugador");
        self.inicio = self
            .jugador
            .and_then(|j| ctx.world.get::<&Transform>(j).ok().map(|t| t.position))
            .unwrap_or_default();
        self.monedas_nivel = 0;
        self.monedas_nivel_total = ctx
            .world
            .query::<&Tags>()
            .iter()
            .filter(|tags| tags.has("moneda"))
            .count() as u32;
        if let Some(fondo) = escena.background {
            ctx.clear_color = fondo;
        }
        self.tinte = escena
            .property::<String>("tinte_cielo")
            .and_then(|t| Color::from_hex(&t))
            .unwrap_or(Color::WHITE);
        self.escena = escena;
        self.estado = Estado::Jugando;
        self.invulnerable = 0.0;
        self.coyote = 0.0;
        self.buffer_salto = 0.0;
        ctx.camera.position = self.inicio;
        self.seguir_con_camara(ctx, 1.0);
    }

    fn sonar(&self, ctx: &mut Context, sonido: Option<SoundId>, tono: f32) {
        if let Some(s) = sonido {
            ctx.audio.play_with(s, 0.8, tono);
        }
    }

    fn posicion(&self, ctx: &Context, e: Entity) -> Option<Vec2> {
        ctx.world.get::<&Transform>(e).ok().map(|t| t.position)
    }

    fn herir(&mut self, ctx: &mut Context) {
        if self.invulnerable > 0.0 || self.estado != Estado::Jugando {
            return;
        }
        self.vidas = self.vidas.saturating_sub(1);
        self.sonar(ctx, self.sonidos.golpe, 1.0);
        self.estado = Estado::Herido(1.0);
        if let Some(j) = self.jugador
            && let Ok(mut c) = ctx.world.get::<&mut CharacterController>(j)
        {
            c.velocity = vec2(0.0, 260.0);
        }
    }

    fn reaparecer(&mut self, ctx: &mut Context) {
        if let Some(j) = self.jugador {
            teleport(&mut ctx.world, j, self.inicio);
            if let Ok(mut c) = ctx.world.get::<&mut CharacterController>(j) {
                c.velocity = Vec2::ZERO;
            }
        }
        self.invulnerable = INVULNERABLE;
        self.estado = Estado::Jugando;
    }

    /// Control del personaje: aceleración, salto con "coyote time" y buffer.
    fn mover_jugador(&mut self, ctx: &mut Context, dt: f32) {
        let Some(j) = self.jugador else { return };
        let mut eje = ctx.input.axis(KeyCode::ArrowLeft, KeyCode::ArrowRight)
            + ctx.input.axis(KeyCode::KeyA, KeyCode::KeyD);
        if self.demo {
            eje = 1.0;
        }
        let eje = if self.estado == Estado::Jugando {
            eje.clamp(-1.0, 1.0)
        } else {
            0.0
        };

        let Ok(mut c) = ctx.world.get::<&mut CharacterController>(j) else {
            return;
        };
        if c.grounded {
            self.coyote = COYOTE;
        } else {
            self.coyote -= dt;
        }

        let objetivo = eje * VEL_CORRER;
        let acel = if c.grounded { ACEL_SUELO } else { ACEL_AIRE } * dt;
        c.velocity.x += (objetivo - c.velocity.x).clamp(-acel, acel);

        let mut salto = false;
        if self.buffer_salto > 0.0 && self.coyote > 0.0 && self.estado == Estado::Jugando {
            c.velocity.y = VEL_SALTO;
            self.buffer_salto = 0.0;
            self.coyote = 0.0;
            salto = true;
        }
        // Salto variable: si se suelta el botón, el salto se corta.
        if !self.salto_mantenido && c.velocity.y > VEL_SALTO * 0.4 {
            c.velocity.y = VEL_SALTO * 0.4;
        }
        c.velocity.y = c.velocity.y.max(-VEL_CAIDA_MAX);
        drop(c);

        if salto {
            self.sonar(ctx, self.sonidos.salto, 1.0);
        }
    }

    /// Las babosas caminan y se dan la vuelta en las paredes y los bordes.
    fn mover_enemigos(ctx: &mut Context) {
        let physics = &ctx.physics;
        for (patrulla, c, t) in ctx
            .world
            .query_mut::<(&mut Patrulla, &mut CharacterController, &Transform)>()
        {
            let delante = t.position + vec2(patrulla.direccion * 7.0, -2.0);
            let hay_suelo = physics.raycast(delante, vec2(0.0, -1.0), 12.0).is_some();
            if c.hit_wall || (c.grounded && !hay_suelo) {
                patrulla.direccion = -patrulla.direccion;
            }
            c.velocity.x = patrulla.direccion * patrulla.velocidad;
        }
    }

    /// Monedas, pinchos, enemigos y meta: lo que toca el jugador.
    fn colisiones(&mut self, ctx: &mut Context) {
        let Some(j) = self.jugador else { return };
        if self.estado != Estado::Jugando {
            return;
        }
        let Some(pos) = self.posicion(ctx, j) else {
            return;
        };
        let cayendo = ctx
            .world
            .get::<&CharacterController>(j)
            .is_ok_and(|c| c.velocity.y < 0.0);

        for otro in ctx.physics.overlapping(j) {
            let tags = match ctx.world.get::<&Tags>(otro) {
                Ok(tags) => (*tags).clone(),
                Err(_) => continue,
            };
            if tags.has("moneda") {
                let _ = ctx.world.despawn(otro);
                self.monedas += 1;
                self.monedas_nivel += 1;
                let tono = 1.0 + (self.monedas_nivel % 5) as f32 * 0.05;
                self.sonar(ctx, self.sonidos.moneda, tono);
            } else if tags.has("enemigo") {
                let encima = self
                    .posicion(ctx, otro)
                    .is_some_and(|e| cayendo && pos.y > e.y + 4.0);
                if encima {
                    let _ = ctx.world.despawn(otro);
                    if let Ok(mut c) = ctx.world.get::<&mut CharacterController>(j) {
                        c.velocity.y = REBOTE_PISOTON;
                    }
                    self.sonar(ctx, self.sonidos.pisoton, 1.0);
                } else {
                    self.herir(ctx);
                }
            } else if tags.has("peligro") {
                self.herir(ctx);
            } else if tags.has("meta") {
                self.estado = Estado::NivelSuperado(2.5);
                self.sonar(ctx, self.sonidos.victoria, 1.0);
            }
        }

        // Caer por un agujero.
        if let Some(limites) = self.escena.bounds
            && pos.y < limites.min.y - 48.0
        {
            self.herir(ctx);
        }
    }

    /// Animación y orientación de los sprites según lo que hace cada personaje.
    fn animar(&self, ctx: &mut Context) {
        if let Some(j) = self.jugador
            && let Ok((c, sprite, anim)) = ctx.world.query_one_mut::<(
                &CharacterController,
                &mut SpriteRenderer,
                &mut SpriteAnimator,
            )>(j)
        {
            let animacion = if !c.grounded {
                if c.velocity.y > 0.0 { "saltar" } else { "caer" }
            } else if c.velocity.x.abs() > 10.0 {
                "correr"
            } else {
                "quieto"
            };
            anim.play(animacion);
            if c.velocity.x.abs() > 1.0 {
                sprite.flip_x = c.velocity.x < 0.0;
            }
            // Parpadeo mientras es invulnerable; rojo al recibir daño.
            sprite.visible = self.invulnerable <= 0.0 || (self.invulnerable * 12.0) as i32 % 2 == 0;
            sprite.color = if matches!(self.estado, Estado::Herido(_)) {
                Color::srgb(1.0, 0.5, 0.5)
            } else {
                Color::WHITE
            };
        }
        for (patrulla, sprite) in ctx.world.query_mut::<(&Patrulla, &mut SpriteRenderer)>() {
            sprite.flip_x = patrulla.direccion < 0.0;
        }
    }

    /// La cámara sigue al jugador con suavidad, sin salirse del nivel.
    fn seguir_con_camara(&self, ctx: &mut Context, suavidad: f32) {
        let Some(objetivo) = self
            .jugador
            .and_then(|j| {
                ctx.world
                    .get::<&GlobalTransform>(j)
                    .ok()
                    .map(|g| g.0.position)
            })
            .or_else(|| self.jugador.and_then(|j| self.posicion(ctx, j)))
        else {
            return;
        };
        let visible = ctx.visible_world_size();
        let mut cam = ctx
            .camera
            .position
            .lerp(objetivo + vec2(0.0, 24.0), suavidad);
        if let Some(b) = self.escena.bounds {
            for eje in 0..2 {
                let (min, max, medio) = (b.min[eje], b.max[eje], visible[eje] * 0.5);
                cam[eje] = if max - min <= visible[eje] {
                    (min + max) * 0.5
                } else {
                    cam[eje].clamp(min + medio, max - medio)
                };
            }
        }
        // Ajustar a la rejilla de píxeles de pantalla para que el pixel art no "tiemble".
        let ppu = ctx.camera.pixels_per_unit(ctx.window_size());
        if ppu > 0.0 {
            cam = (cam * ppu).round() / ppu;
        }
        ctx.camera.position = cam;
    }

    /// Dibuja una imagen repetida en horizontal que se mueve más despacio que
    /// la cámara (efecto *parallax*: parece que está lejos).
    fn parallax(&self, ctx: &mut Context, textura: Option<TextureId>, factor: f32, capa: i32) {
        let Some(tex) = textura else { return };
        let Some((tw, th)) = ctx.texture_size(tex) else {
            return;
        };
        let vista = ctx.visible_world_rect();
        let escala = vista.size().y / th as f32;
        let ancho = tw as f32 * escala;
        let desplazamiento = ctx.camera.position.x * factor;
        let primero = ((vista.min.x - desplazamiento) / ancho).floor() as i32;
        let ultimo = ((vista.max.x - desplazamiento) / ancho).ceil() as i32;
        for k in primero..ultimo {
            ctx.draw.sprite(
                Sprite::new(tex)
                    .at(vec2(desplazamiento + k as f32 * ancho, vista.min.y))
                    .size(vec2(ancho + 0.5, vista.size().y))
                    .anchor(Anchor::BottomLeft)
                    .color(self.tinte)
                    .layer(capa),
            );
        }
    }

    fn hud(&self, ctx: &mut Context) {
        let (w, h) = ctx.window_size();
        let (w, h) = (w as f32, h as f32);
        let s = h / 720.0;
        let sombra = Color::BLACK.with_alpha(0.6);
        ctx.draw.set_space(Space::Screen);

        let corazones =
            "♥".repeat(self.vidas as usize) + &"♡".repeat((VIDAS - self.vidas.min(VIDAS)) as usize);
        let lineas = [
            (
                format!(
                    "Monedas {}  ({}/{})",
                    self.monedas, self.monedas_nivel, self.monedas_nivel_total
                ),
                Anchor::TopLeft,
                vec2(24.0 * s, 20.0 * s),
            ),
            (corazones, Anchor::TopRight, vec2(w - 24.0 * s, 16.0 * s)),
            (
                self.escena.name.clone(),
                Anchor::Top,
                vec2(w * 0.5, 20.0 * s),
            ),
        ];
        for (texto, ancla, pos) in lineas {
            for (offset, color) in [(vec2(2.0, 2.0) * s, sombra), (Vec2::ZERO, Color::WHITE)] {
                ctx.draw.text(
                    Text::new(texto.clone())
                        .at(pos + offset)
                        .size(30.0 * s)
                        .anchor(ancla)
                        .color(color)
                        .layer(100),
                );
            }
        }

        let mensaje = match self.estado {
            Estado::NivelSuperado(_) => Some(("¡Nivel superado!", "")),
            Estado::Victoria => Some(("¡Has ganado!", "Pulsa Enter para jugar otra vez")),
            Estado::GameOver => Some(("Fin de la partida", "Pulsa Enter para volver a empezar")),
            _ => None,
        };
        if let Some((titulo, sub)) = mensaje {
            ctx.draw.rect(
                vec2(w * 0.5, h * 0.5),
                vec2(w, 170.0 * s),
                Color::BLACK.with_alpha(0.45),
            );
            ctx.draw.text(
                Text::new(titulo)
                    .at(vec2(w * 0.5, h * 0.5 - 20.0 * s))
                    .size(64.0 * s)
                    .color(Color::srgb_u8(255, 220, 90))
                    .layer(101),
            );
            ctx.draw.text(
                Text::new(sub)
                    .at(vec2(w * 0.5, h * 0.5 + 45.0 * s))
                    .size(28.0 * s)
                    .layer(101),
            );
        }

        if let Some(error) = &self.error {
            ctx.draw.rect(
                vec2(w * 0.5, h * 0.5),
                vec2(w, 220.0 * s),
                Color::srgb_u8(120, 20, 30).with_alpha(0.9),
            );
            ctx.draw.text(
                Text::new(format!(
                    "Error en el nivel:\n{error}\n\nCorrige el archivo y guárdalo."
                ))
                .at(vec2(w * 0.5, h * 0.5))
                .size(24.0 * s)
                .layer(102),
            );
        }

        ctx.draw.text(
            Text::new("←/→ moverse · Espacio saltar · R reiniciar · M música · Esc salir")
                .at(vec2(w * 0.5, h - 14.0 * s))
                .size(20.0 * s)
                .anchor(Anchor::Bottom)
                .color(Color::WHITE.with_alpha(0.75))
                .layer(100),
        );
        ctx.draw.set_space(Space::World);
    }
}

impl Game for Plataformas {
    fn start(&mut self, ctx: &mut Context) {
        // Física a la escala del juego: "1 metro" = 1 tile de 16 unidades.
        ctx.physics = Physics::new(vec2(0.0, GRAVEDAD), 16.0);
        // Pixel art: sin suavizado al ampliar.
        ctx.assets.default_filter = TextureFilter::Nearest;
        // Componente propio que pueden usar los prefabs.
        ctx.components.register::<Patrulla>("patrulla");

        let mut sonido = |ruta: &str| match ctx.sound(ruta) {
            Ok(s) => Some(s),
            Err(e) => {
                log::warn!("{e}");
                None
            }
        };
        self.sonidos = Sonidos {
            salto: sonido("sonidos/salto.wav"),
            moneda: sonido("sonidos/moneda.wav"),
            golpe: sonido("sonidos/golpe.wav"),
            pisoton: sonido("sonidos/pisoton.wav"),
            victoria: sonido("sonidos/victoria.wav"),
            musica: sonido("sonidos/musica.wav"),
        };
        self.cielo = ctx.texture("imagenes/cielo.png").ok();
        self.colinas = ctx.texture("imagenes/colinas.png").ok();
        if let Some(m) = self.sonidos.musica {
            ctx.audio.play_music(m, 0.35);
        }
        self.cargar_nivel(ctx);
    }

    fn fixed_update(&mut self, ctx: &mut Context) {
        let dt = ctx.time.fixed_delta_secs();
        self.buffer_salto -= dt;
        self.invulnerable -= dt;
        self.mover_jugador(ctx, dt);
        Self::mover_enemigos(ctx);
        self.colisiones(ctx);
    }

    fn update(&mut self, ctx: &mut Context) {
        let dt = ctx.time.delta_secs();
        let input = &ctx.input;
        let salto = [KeyCode::Space, KeyCode::ArrowUp, KeyCode::KeyW];
        if salto.iter().any(|k| input.key_pressed(*k)) {
            self.buffer_salto = BUFFER_SALTO;
        }
        self.salto_mantenido = salto.iter().any(|k| input.key_down(*k));
        if self.demo {
            // El modo demo salta cada cierto tiempo para mostrar el juego en movimiento.
            self.demo_tiempo += dt;
            self.salto_mantenido = true;
            if self.demo_tiempo > 0.9 {
                self.demo_tiempo = 0.0;
                self.buffer_salto = BUFFER_SALTO;
            }
        }

        if ctx.input.key_pressed(KeyCode::Escape) {
            ctx.exit();
        }
        if ctx.input.key_pressed(KeyCode::KeyR) {
            self.cargar_nivel(ctx);
        }
        if ctx.input.key_pressed(KeyCode::KeyM) {
            self.musica_activa = !self.musica_activa;
            match (self.musica_activa, self.sonidos.musica) {
                (true, Some(m)) => ctx.audio.play_music(m, 0.35),
                _ => ctx.audio.stop_music(),
            }
        }

        // Recarga en caliente: si cambia el nivel o un prefab, se vuelve a cargar.
        let cambiado = ctx
            .changed_assets()
            .iter()
            .any(|p| p == NIVELES[self.nivel] || p.starts_with("prefabs/"));
        if cambiado {
            log::info!("recargando el nivel");
            self.cargar_nivel(ctx);
        }

        match self.estado {
            Estado::Herido(t) => {
                let t = t - dt;
                if t > 0.0 {
                    self.estado = Estado::Herido(t);
                } else if self.vidas == 0 {
                    self.estado = Estado::GameOver;
                } else {
                    self.reaparecer(ctx);
                }
            }
            Estado::NivelSuperado(t) => {
                let t = t - dt;
                if t > 0.0 {
                    self.estado = Estado::NivelSuperado(t);
                } else if self.nivel + 1 < NIVELES.len() {
                    self.nivel += 1;
                    self.cargar_nivel(ctx);
                } else {
                    self.estado = Estado::Victoria;
                }
            }
            Estado::Victoria | Estado::GameOver => {
                if ctx.input.key_pressed(KeyCode::Enter) {
                    self.nivel = 0;
                    self.vidas = VIDAS;
                    self.monedas = 0;
                    self.cargar_nivel(ctx);
                }
            }
            Estado::Jugando => {}
        }

        self.animar(ctx);
    }

    fn render(&mut self, ctx: &mut Context, _alpha: f32) {
        let suavidad = 1.0 - (-ctx.time.delta_secs() * 8.0).exp();
        self.seguir_con_camara(ctx, suavidad);
        self.parallax(ctx, self.cielo, 0.9, -100);
        self.parallax(ctx, self.colinas, 0.6, -90);
        self.hud(ctx);
    }
}

fn main() -> Result<(), RunError> {
    let config = AppConfig::new("Plataformas — Motor")
        .with_size(1280, 720)
        .with_camera(Camera2D::fixed_height(240.0))
        .with_assets(concat!(env!("CARGO_MANIFEST_DIR"), "/assets"));
    run(config, Plataformas::new())
}
