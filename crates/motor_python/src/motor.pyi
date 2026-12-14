"""Motor: API de scripting en Python (stub de tipos para el editor y la IA).

Un script es una clase que hereda de ``Script``. El motor crea una instancia
por cada entidad que la usa y llama a sus métodos ``on_start``, ``on_update``,
``on_fixed_update``, ``on_collision``, ``on_collision_end`` y ``on_destroy``.

Coordenadas del mundo: X hacia la derecha, Y hacia **arriba**. Ángulos en grados.
Colores: ``"#rrggbb"``, ``"#rrggbbaa"``, un nombre (``"rojo"``, ``"blue"``...),
``(r, g, b)`` con enteros 0..255 o ``(r, g, b, a)`` con decimales 0..1.
"""

from typing import Any, Iterator, Optional, Sequence, Tuple, Union, overload

VecLike = Union["Vec2", Tuple[float, float], Sequence[float]]
ColorLike = Union[str, Tuple[int, int, int], Tuple[int, int, int, int], Tuple[float, ...]]

class Vec2:
    """Vector 2D inmutable. Admite ``+``, ``-``, ``*`` y ``/`` (con números o
    con otro vector) y se puede desempaquetar: ``x, y = v``."""

    ZERO: Vec2
    ONE: Vec2
    UP: Vec2
    DOWN: Vec2
    LEFT: Vec2
    RIGHT: Vec2
    @overload
    def __init__(self, x: float = 0.0, y: float = 0.0) -> None:
        """``Vec2(3, 4)``; sin argumentos es ``Vec2(0, 0)``."""
    @overload
    def __init__(self, v: Vec2 | tuple[float, float], /) -> None:
        """Copia otro vector o convierte una tupla: ``Vec2((3, 4))``."""
    @property
    def x(self) -> float: ...
    @property
    def y(self) -> float: ...
    @staticmethod
    def from_angle(degrees: float) -> Vec2:
        """Vector de longitud 1 en esa dirección (0 = derecha, 90 = arriba)."""
    def length(self) -> float: ...
    def length_squared(self) -> float: ...
    def normalized(self) -> Vec2:
        """El mismo vector con longitud 1 (o ``Vec2(0, 0)`` si era cero)."""
    def distance_to(self, other: VecLike) -> float: ...
    def direction_to(self, other: VecLike) -> Vec2:
        """Dirección (longitud 1) desde este punto hacia ``other``."""
    def dot(self, other: VecLike) -> float: ...
    def angle(self) -> float:
        """Ángulo en grados (0 = derecha, 90 = arriba)."""
    def rotated(self, degrees: float) -> Vec2: ...
    def lerp(self, other: VecLike, t: float) -> Vec2:
        """Mezcla: ``t = 0`` → este vector, ``t = 1`` → ``other``."""
    def clamped(self, max_length: float) -> Vec2:
        """El vector con la longitud limitada a ``max_length``."""
    def __add__(self, other: VecLike) -> Vec2: ...
    def __radd__(self, other: VecLike) -> Vec2: ...
    def __sub__(self, other: VecLike) -> Vec2: ...
    def __rsub__(self, other: VecLike) -> Vec2: ...
    def __mul__(self, other: Union[float, VecLike]) -> Vec2: ...
    def __rmul__(self, other: Union[float, VecLike]) -> Vec2: ...
    def __truediv__(self, other: Union[float, VecLike]) -> Vec2: ...
    def __neg__(self) -> Vec2: ...
    def __abs__(self) -> float: ...
    def __len__(self) -> int: ...
    def __getitem__(self, index: int) -> float: ...
    def __iter__(self) -> Iterator[float]: ...

class Entity:
    """Una entidad del juego. Cada propiedad lee o cambia sus componentes."""

    @property
    def alive(self) -> bool:
        """¿Sigue existiendo? (``False`` después de ``destroy()``)."""
    @property
    def id(self) -> int: ...
    name: Optional[str]
    position: Vec2
    """Posición (relativa al padre si tiene)."""
    rotation: float
    """Rotación en grados (antihoraria)."""
    scale: Vec2
    """Escala; se puede asignar un número: ``entidad.scale = 2``."""
    @property
    def world_position(self) -> Vec2:
        """Posición en el mundo, teniendo en cuenta a los padres."""
    velocity: Vec2
    """Velocidad de un ``personaje`` o un ``cuerpo`` dinámico (unidades/s)."""
    def apply_impulse(self, impulse: VecLike) -> None:
        """Empuja un cuerpo dinámico."""
    @property
    def grounded(self) -> bool:
        """¿El personaje está en el suelo?"""
    @property
    def on_wall(self) -> bool:
        """¿El personaje chocó con una pared en el último paso?"""
    @property
    def on_ceiling(self) -> bool:
        """¿El personaje chocó con el techo en el último paso?"""
    def touching(self) -> list[Entity]:
        """Entidades que la tocan ahora mismo."""
    @property
    def tags(self) -> list[str]: ...
    def has_tag(self, tag: str) -> bool: ...
    def add_tag(self, tag: str) -> None: ...
    def remove_tag(self, tag: str) -> None: ...
    color: str
    """Tinte del sprite (se lee como ``"#rrggbb"``; se puede asignar cualquier color)."""
    visible: bool
    flip_x: bool
    flip_y: bool
    layer: int
    """Capa de dibujo del sprite (más alta = delante)."""
    size: Vec2
    """Tamaño del sprite en el mundo."""
    frame: int
    """Cuadro de la hoja de sprites."""
    def play(self, animation: str) -> None:
        """Reproduce una animación del ``animador`` (si no es ya la actual)."""
    @property
    def animation(self) -> str: ...
    @property
    def animation_finished(self) -> bool: ...
    @property
    def parent(self) -> Optional[Entity]: ...
    @property
    def children(self) -> list[Entity]: ...
    @property
    def script(self) -> Optional[Any]:
        """El script de la entidad (o ``None``)."""
    def add_script(self, script: type, **fields: Any) -> Any:
        """Añade un script (clase que hereda de ``Script``) y devuelve la instancia."""
    def destroy(self) -> None:
        """Destruye la entidad y sus hijos al terminar la fase actual."""

class Script:
    """Base de los scripts. Las variables de clase son campos con valor por defecto."""

    @property
    def entity(self) -> Entity: ...
    position: Vec2
    rotation: float
    scale: Vec2
    velocity: Vec2
    @property
    def name(self) -> Optional[str]: ...
    def has_tag(self, tag: str) -> bool: ...
    def destroy(self) -> None: ...
    def on_start(self) -> None:
        """Una vez, al aparecer la entidad."""
    def on_update(self, dt: float) -> None:
        """En cada cuadro. ``dt`` = segundos desde el cuadro anterior."""
    def on_fixed_update(self, dt: float) -> None:
        """A ritmo fijo (60 veces por segundo), justo antes de la física."""
    def on_collision(self, other: Entity) -> None:
        """Cuando empieza a tocar a otra entidad (sensores y choques)."""
    def on_collision_end(self, other: Entity) -> None:
        """Cuando deja de tocarla."""
    def on_destroy(self) -> None:
        """Justo antes de desaparecer (también al cambiar de escena)."""

class Key:
    """Teclas. Son textos: ``Input.key_down("a")`` también funciona."""

    A: str
    B: str
    C: str
    D: str
    E: str
    F: str
    G: str
    H: str
    I: str
    J: str
    K: str
    L: str
    M: str
    N: str
    O: str
    P: str
    Q: str
    R: str
    S: str
    T: str
    U: str
    V: str
    W: str
    X: str
    Y: str
    Z: str
    DIGIT_0: str
    DIGIT_1: str
    DIGIT_2: str
    DIGIT_3: str
    DIGIT_4: str
    DIGIT_5: str
    DIGIT_6: str
    DIGIT_7: str
    DIGIT_8: str
    DIGIT_9: str
    F1: str
    F2: str
    F3: str
    F4: str
    F5: str
    F6: str
    F7: str
    F8: str
    F9: str
    F10: str
    F11: str
    F12: str
    SPACE: str
    ENTER: str
    ESCAPE: str
    TAB: str
    BACKSPACE: str
    DELETE: str
    SHIFT: str
    CTRL: str
    ALT: str
    UP: str
    DOWN: str
    LEFT: str
    RIGHT: str

class Mouse:
    LEFT: str
    RIGHT: str
    MIDDLE: str

class _Input:
    def key_down(self, key: str) -> bool:
        """¿Está pulsada? (Mientras se mantiene.)"""
    def key_pressed(self, key: str) -> bool:
        """¿Se pulsó en este cuadro? Úsalo en ``on_update``, no en ``on_fixed_update``."""
    def key_released(self, key: str) -> bool: ...
    def axis(self, negative: str, positive: str) -> float:
        """-1, 0 o 1 según qué tecla esté pulsada."""
    def vector(
        self,
        left: Optional[str] = None,
        right: Optional[str] = None,
        down: Optional[str] = None,
        up: Optional[str] = None,
    ) -> Vec2:
        """Dirección de movimiento de longitud 0 o 1. Sin argumentos: WASD y flechas."""
    def any_key_pressed(self) -> bool: ...
    def mouse_position(self) -> Vec2:
        """Posición del ratón en el mundo."""
    def mouse_screen(self) -> Vec2:
        """Posición del ratón en la ventana (píxeles, Y hacia abajo)."""
    def mouse_down(self, button: str = "LEFT") -> bool: ...
    def mouse_pressed(self, button: str = "LEFT") -> bool: ...
    def mouse_released(self, button: str = "LEFT") -> bool: ...
    def scroll(self) -> float: ...

class _Draw:
    """Dibujo inmediato: dura un cuadro, así que llámalo en cada ``on_update``.
    Con ``screen=True`` las coordenadas son píxeles de la ventana (origen arriba
    a la izquierda, Y hacia abajo): útil para marcadores y menús."""

    def rect(
        self,
        center: VecLike,
        size: VecLike,
        color: Optional[ColorLike] = None,
        rotation: float = 0.0,
        screen: bool = False,
        layer: Optional[int] = None,
    ) -> None: ...
    def rect_outline(
        self,
        center: VecLike,
        size: VecLike,
        color: Optional[ColorLike] = None,
        thickness: float = 1.0,
        screen: bool = False,
        layer: Optional[int] = None,
    ) -> None: ...
    def circle(
        self,
        center: VecLike,
        radius: float,
        color: Optional[ColorLike] = None,
        screen: bool = False,
        layer: Optional[int] = None,
    ) -> None: ...
    def line(
        self,
        start: VecLike,
        end: VecLike,
        color: Optional[ColorLike] = None,
        thickness: float = 1.0,
        screen: bool = False,
        layer: Optional[int] = None,
    ) -> None: ...
    def text(
        self,
        text: Any,
        position: VecLike,
        size: float = 16.0,
        color: Optional[ColorLike] = None,
        anchor: str = "center",
        screen: bool = False,
        layer: Optional[int] = None,
    ) -> None:
        """``anchor``: "center", "top_left", "top", "top_right", "left", "right",
        "bottom_left", "bottom" o "bottom_right"."""
    def image(
        self,
        path: str,
        position: VecLike,
        size: Optional[VecLike] = None,
        rotation: float = 0.0,
        color: Optional[ColorLike] = None,
        flip_x: bool = False,
        anchor: str = "center",
        screen: bool = False,
        layer: Optional[int] = None,
    ) -> None: ...

class _Camera:
    position: Vec2
    """Punto del mundo en el centro de la pantalla."""
    zoom: float
    def follow(self, entity: Optional[Entity], speed: float = 8.0) -> None:
        """Sigue a una entidad (``None`` = dejar de seguir). ``speed=0``: pegada a ella."""
    bounds: Optional[Tuple[Vec2, Vec2]]
    """``(min, max)`` que la cámara no muestra por fuera (se ajusta al mapa de tiles)."""
    @property
    def visible_rect(self) -> Tuple[Vec2, Vec2]: ...
    def screen_to_world(self, point: VecLike) -> Vec2: ...
    def world_to_screen(self, point: VecLike) -> Vec2: ...

class _Scene:
    def load(self, path: str) -> None:
        """Cambia de escena al terminar el cuadro (``"escenas/nivel2.json"``)."""
    def reload(self) -> None: ...
    def spawn(
        self,
        prefab: Optional[str] = None,
        position: Optional[VecLike] = None,
        *,
        name: Optional[str] = None,
        script: Optional[Union[type, str]] = None,
        components: Optional[dict] = None,
        tags: Optional[list[str]] = None,
        **fields: Any,
    ) -> Entity:
        """Crea una entidad desde un prefab (``prefabs/<nombre>.json``) y/o con
        componentes como en el JSON. ``fields`` son valores para los campos del
        script (el de ``script=`` o el que traiga el prefab), antes de ``on_start``."""
    def find(self, name: str) -> Optional[Entity]: ...
    def find_all(self, tag: str) -> list[Entity]:
        """Entidades con esa etiqueta."""
    def entities(self) -> list[Entity]: ...
    @property
    def name(self) -> str: ...
    @property
    def path(self) -> Optional[str]: ...
    @property
    def properties(self) -> dict:
        """Datos libres de la escena (``"propiedades"`` en el JSON)."""
    @property
    def bounds(self) -> Optional[Tuple[Vec2, Vec2]]: ...
    def raycast(
        self, origin: VecLike, direction: VecLike, distance: float = 10000.0
    ) -> Optional[Tuple[Entity, Vec2]]:
        """Lo primero sólido en esa dirección: ``(entidad, punto)`` o ``None``."""
    gravity: Vec2
    background: str

class _Time:
    @property
    def delta(self) -> float: ...
    @property
    def fixed_delta(self) -> float: ...
    @property
    def elapsed(self) -> float:
        """Segundos desde que empezó el juego."""
    @property
    def frame(self) -> int: ...
    @property
    def fps(self) -> float: ...

class _Audio:
    def play(self, path: str, volume: float = 1.0, pitch: float = 1.0) -> None:
        """Reproduce un sonido WAV u OGG (``"sonidos/salto.wav"``)."""
    def play_music(self, path: str, volume: float = 0.6) -> None:
        """Música de fondo en bucle."""
    def stop_music(self) -> None: ...
    volume: float

class _Game:
    def quit(self) -> None: ...
    title: str
    paused: bool
    """Detiene la física, las animaciones y ``on_fixed_update`` (``on_update`` sigue)."""
    @property
    def window_size(self) -> Tuple[int, int]: ...
    def screenshot(self, path: str) -> None: ...

class _UI:
    """Interfaz del juego: botones, menús, barras, paneles y textos.

    Como ``Draw``, se dibuja durante un cuadro: llámalo en cada ``on_update``.
    Usa coordenadas de la ventana (píxeles, origen arriba a la izquierda, Y
    hacia abajo); ``position`` es el centro del elemento o la esquina que diga
    ``anchor`` ("top_left", "top", "bottom_right"...).

    ``UI.button`` devuelve ``True`` en el cuadro en que se hace clic.
    ``UI.menu`` se maneja con el ratón o con el teclado (flechas o W/S y Enter)
    y devuelve el número de la opción elegida o ``None``."""

    font_size: int
    text_color: ColorLike
    button_color: ColorLike
    hover_color: ColorLike
    accent_color: ColorLike
    panel_color: ColorLike
    layer: int
    """Capa de dibujo de la interfaz (encima de lo demás)."""
    @property
    def center(self) -> Vec2:
        """Centro de la ventana."""
    def hovered(self, position: VecLike, size: VecLike, anchor: str = "center") -> bool: ...
    def label(
        self,
        text: Any,
        position: VecLike,
        size: Optional[float] = None,
        color: Optional[ColorLike] = None,
        anchor: str = "center",
    ) -> None: ...
    def panel(
        self,
        position: VecLike,
        size: VecLike,
        color: Optional[ColorLike] = None,
        border: Optional[ColorLike] = None,
        anchor: str = "center",
    ) -> None: ...
    def bar(
        self,
        position: VecLike,
        size: VecLike,
        value: float,
        maximum: float = 1.0,
        color: ColorLike = "#e53935",
        background: ColorLike = "#000000a0",
        border: Optional[ColorLike] = "#ffffff",
        text: Optional[Any] = None,
        anchor: str = "center",
    ) -> None:
        """Barra de vida, energía, tiempo...: se llena según ``value / maximum``."""
    def button(
        self,
        text: Any,
        position: VecLike,
        size: VecLike = (220, 46),
        anchor: str = "center",
        selected: bool = False,
        id: Optional[Any] = None,
    ) -> bool:
        """``True`` en el cuadro en que se hace clic en él."""
    def menu(
        self,
        options: Sequence[Any],
        position: Optional[VecLike] = None,
        title: Optional[str] = None,
        width: float = 280,
        spacing: float = 58,
        id: Optional[Any] = None,
    ) -> Optional[int]:
        """Menú vertical (ratón o teclado). Devuelve el número de la opción
        elegida en este cuadro (0 la primera) o ``None``."""

class _Save:
    """Guardar datos entre partidas (récords, opciones, progreso). Cada nombre
    es un archivo JSON en la carpeta ``partidas/`` del proyecto. Se guardan
    números, textos, listas, diccionarios y ``Vec2`` (vuelven como ``[x, y]``)."""

    def store(self, name: str, data: Any) -> None:
        """Guarda ``data`` con ese nombre: ``Save.store("record", {"tiempo": 12.5})``."""
    def load(self, name: str, default: Any = None) -> Any:
        """Lo guardado con ese nombre, o ``default`` si no hay nada."""
    def exists(self, name: str) -> bool: ...
    def delete(self, name: str) -> None: ...

Input: _Input
Draw: _Draw
Camera: _Camera
Scene: _Scene
Time: _Time
Audio: _Audio
Game: _Game
UI: _UI
Save: _Save
