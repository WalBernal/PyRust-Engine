"""Motor: API de scripting en Python.

Un script es una clase que hereda de ``Script``. El motor crea una instancia
por cada entidad que la usa y llama a sus métodos:

- ``on_start(self)``: una vez, al aparecer la entidad.
- ``on_update(self, dt)``: en cada cuadro (``dt`` = segundos desde el anterior).
- ``on_fixed_update(self, dt)``: a ritmo fijo (60 veces por segundo), antes de la física.
- ``on_collision(self, otra)``: cuando empieza a tocar otra entidad.
- ``on_collision_end(self, otra)``: cuando deja de tocarla.
- ``on_destroy(self)``: justo antes de desaparecer.

Las variables de clase son los "campos" del script: tienen un valor por
defecto y cada entidad puede cambiarlo desde la escena o el prefab.
"""

import importlib
import json
import os
import sys
import traceback

from _motor import (
    Audio,
    Camera,
    Draw,
    Entity,
    Game,
    Input,
    Scene,
    Time,
    Vec2,
    _key_names,
    _scripts_running,
)

__all__ = [
    "Audio",
    "Camera",
    "Draw",
    "Entity",
    "Game",
    "Input",
    "Key",
    "Mouse",
    "Save",
    "Scene",
    "Script",
    "Time",
    "UI",
    "Vec2",
]


class Key:
    """Nombres de teclas: ``Key.A`` ... ``Key.Z``, ``Key.DIGIT_0`` ... ``Key.DIGIT_9``,
    ``Key.F1`` ... ``Key.F12``, ``Key.SPACE``, ``Key.ENTER``, ``Key.ESCAPE``,
    ``Key.UP``, ``Key.DOWN``, ``Key.LEFT``, ``Key.RIGHT``, ``Key.SHIFT``...

    Son textos: ``Input.key_down("a")`` también funciona.
    """


for _name, _value in _key_names():
    setattr(Key, _name, _value)
del _name, _value


class Mouse:
    """Botones del ratón."""

    LEFT = "LEFT"
    RIGHT = "RIGHT"
    MIDDLE = "MIDDLE"


_ANCHORS = {
    "center": (0.0, 0.0),
    "top_left": (0.5, 0.5),
    "top": (0.0, 0.5),
    "top_right": (-0.5, 0.5),
    "left": (0.5, 0.0),
    "right": (-0.5, 0.0),
    "bottom_left": (0.5, -0.5),
    "bottom": (0.0, -0.5),
    "bottom_right": (-0.5, -0.5),
}


class _UI:
    """Interfaz del juego: botones, menús, barras, paneles y textos.

    Funciona como ``Draw``: se dibuja durante un cuadro, así que se llama en
    cada ``on_update``. Usa coordenadas de la ventana (píxeles, origen arriba
    a la izquierda, Y hacia abajo) y ``position`` es el centro del elemento,
    o la esquina o el borde que diga ``anchor`` ("top_left", "bottom"...).

    Los colores se pueden cambiar: ``UI.accent_color = "#ff8800"``.
    """

    font_size = 20
    text_color = "#ffffff"
    button_color = "#2b3245"
    hover_color = "#3d4763"
    accent_color = "#f5b942"
    panel_color = "#10131cd9"
    layer = 100

    def __init__(self):
        self._frame = -1
        self._active = None
        self._menus = {}
        self._mouse = None
        self._mouse_moved = False

    def _begin(self):
        frame = Time.frame
        if frame != self._frame:
            self._frame = frame
            mouse = Input.mouse_screen()
            self._mouse_moved = self._mouse is not None and (mouse - self._mouse).length() > 0.5
            self._mouse = mouse
            if not Input.mouse_down("LEFT") and not Input.mouse_released("LEFT"):
                self._active = None

    @staticmethod
    def _box(position, size, anchor):
        size = Vec2(size)
        try:
            fx, fy = _ANCHORS[anchor]
        except KeyError:
            raise ValueError(f"anchor no válido: {anchor!r}. Usa uno de: {', '.join(_ANCHORS)}") from None
        return Vec2(position) + Vec2(size.x * fx, size.y * fy), size

    @property
    def center(self) -> Vec2:
        """Centro de la ventana."""
        w, h = Game.window_size
        return Vec2(w / 2, h / 2)

    def hovered(self, position, size, anchor="center") -> bool:
        """¿Está el ratón sobre ese rectángulo?"""
        center, size = self._box(position, size, anchor)
        m = Input.mouse_screen()
        return abs(m.x - center.x) <= size.x / 2 and abs(m.y - center.y) <= size.y / 2

    def label(self, text, position, size=None, color=None, anchor="center"):
        """Un texto en la pantalla."""
        Draw.text(text, position, size or self.font_size, color or self.text_color,
                  anchor=anchor, screen=True, layer=self.layer)

    def panel(self, position, size, color=None, border=None, anchor="center"):
        """Un rectángulo de fondo (para agrupar o para un cuadro de diálogo)."""
        center, size = self._box(position, size, anchor)
        Draw.rect(center, size, color or self.panel_color, screen=True, layer=self.layer)
        if border:
            Draw.rect_outline(center, size, border, 2, screen=True, layer=self.layer)

    def bar(self, position, size, value, maximum=1.0, color="#e53935", background="#000000a0",
            border="#ffffff", text=None, anchor="center"):
        """Una barra que se llena según ``value`` / ``maximum`` (vida, energía,
        tiempo...). ``text`` se escribe encima (por ejemplo ``f"{vida}/{maxima}"``)."""
        center, size = self._box(position, size, anchor)
        fraction = 0.0 if maximum <= 0 else max(0.0, min(1.0, value / maximum))
        Draw.rect(center, size, background, screen=True, layer=self.layer)
        if fraction > 0:
            fill = Vec2(size.x * fraction, size.y)
            Draw.rect(Vec2(center.x - size.x / 2 + fill.x / 2, center.y), fill, color,
                      screen=True, layer=self.layer)
        if border:
            Draw.rect_outline(center, size, border, 2, screen=True, layer=self.layer)
        if text is not None:
            Draw.text(text, center, min(self.font_size, size.y * 0.8), self.text_color,
                      screen=True, layer=self.layer)

    def button(self, text, position, size=(220, 46), anchor="center", selected=False, id=None) -> bool:
        """Un botón. Devuelve ``True`` en el cuadro en que se hace clic en él.

        ``selected`` lo resalta (como cuando se elige con el teclado)."""
        self._begin()
        center, size = self._box(position, size, anchor)
        key = id if id is not None else ("button", str(text))
        over = self.hovered(center, size)
        if over and Input.mouse_pressed("LEFT"):
            self._active = key
        pressing = self._active == key and Input.mouse_down("LEFT")
        clicked = over and self._active == key and Input.mouse_released("LEFT")
        if clicked:
            self._active = None
        color = self.button_color
        if pressing:
            color = self.accent_color
        elif over or selected:
            color = self.hover_color
        Draw.rect(center, size, color, screen=True, layer=self.layer)
        if selected or over:
            Draw.rect_outline(center, size, self.accent_color, 2, screen=True, layer=self.layer)
        Draw.text(text, center, self.font_size, "#10131c" if pressing else self.text_color,
                  screen=True, layer=self.layer)
        return clicked

    def menu(self, options, position=None, title=None, width=280, spacing=58, id=None):
        """Un menú vertical de botones que también se maneja con el teclado
        (flechas o W/S para moverse, Enter o Espacio para elegir).

        Devuelve el número de la opción elegida en este cuadro (0 la primera)
        o ``None``::

            eleccion = UI.menu(["Jugar", "Opciones", "Salir"], title="Mi juego")
            if eleccion == 0:
                Scene.load("escenas/nivel1.json")
        """
        self._begin()
        options = [str(o) for o in options]
        if not options:
            return None
        key = id if id is not None else ("menu", tuple(options))
        selected = self._menus.get(key, 0) % len(options)
        if Input.key_pressed(Key.DOWN) or Input.key_pressed(Key.S):
            selected = (selected + 1) % len(options)
        if Input.key_pressed(Key.UP) or Input.key_pressed(Key.W):
            selected = (selected - 1) % len(options)
        chosen = None
        if Input.key_pressed(Key.ENTER) or Input.key_pressed(Key.SPACE):
            chosen = selected
        center = Vec2(position) if position is not None else self.center
        top = center.y - spacing * (len(options) - 1) / 2
        if title:
            self.label(title, Vec2(center.x, top - spacing * 1.2), self.font_size * 1.8)
        for i, text in enumerate(options):
            pos = Vec2(center.x, top + i * spacing)
            if self._mouse_moved and self.hovered(pos, (width, spacing * 0.8)):
                selected = i
            if self.button(text, pos, (width, spacing * 0.8), selected=i == selected, id=(key, i)):
                chosen = i
                selected = i
        self._menus[key] = selected
        return chosen


UI = _UI()


class _Save:
    """Guardar datos entre partidas: récords, opciones, progreso...

    Cada nombre es un archivo JSON en la carpeta ``partidas/`` del proyecto
    (se puede abrir y leer). Se guardan números, textos, listas, diccionarios
    y ``Vec2`` (que al cargar vuelven como listas ``[x, y]``)::

        Save.store("record", {"tiempo": 12.5, "nombre": "Ana"})
        record = Save.load("record", {"tiempo": None})
    """

    @staticmethod
    def _path(name):
        if not isinstance(name, str) or not name or not all(c.isalnum() or c in "_-" for c in name):
            raise ValueError(f"nombre no válido para guardar: {name!r} (usa letras, números, _ y -)")
        if not _root_dir:
            raise RuntimeError("no hay ningún proyecto abierto")
        return os.path.join(_root_dir, "partidas", name + ".json")

    def store(self, name, data) -> None:
        """Guarda ``data`` con ese nombre (sustituye lo que hubiera)."""
        path = self._path(name)
        text = json.dumps(data, default=_json_default, indent=2, ensure_ascii=False)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        temp = path + ".tmp"
        with open(temp, "w", encoding="utf-8") as f:
            f.write(text + "\n")
        os.replace(temp, path)

    def load(self, name, default=None):
        """Lo guardado con ese nombre, o ``default`` si no hay nada (o está roto)."""
        path = self._path(name)
        try:
            with open(path, encoding="utf-8") as f:
                return json.load(f)
        except FileNotFoundError:
            return default
        except ValueError as e:
            print(f"partidas/{name}.json no se puede leer ({e}); se usa el valor por defecto")
            return default

    def exists(self, name) -> bool:
        """¿Hay algo guardado con ese nombre?"""
        return os.path.isfile(self._path(name))

    def delete(self, name) -> None:
        """Borra lo guardado con ese nombre (si existe)."""
        try:
            os.remove(self._path(name))
        except FileNotFoundError:
            pass


Save = _Save()


class Script:
    """Base de los scripts. Hereda de ella y escribe los métodos que necesites."""

    @property
    def entity(self) -> Entity:
        """La entidad a la que pertenece este script."""
        return self.__dict__["_entity"]

    @property
    def position(self) -> Vec2:
        """Posición de la entidad (atajo de ``self.entity.position``)."""
        return self.entity.position

    @position.setter
    def position(self, value):
        self.entity.position = value

    @property
    def rotation(self) -> float:
        """Rotación en grados."""
        return self.entity.rotation

    @rotation.setter
    def rotation(self, value):
        self.entity.rotation = value

    @property
    def scale(self) -> Vec2:
        """Escala."""
        return self.entity.scale

    @scale.setter
    def scale(self, value):
        self.entity.scale = value

    @property
    def velocity(self) -> Vec2:
        """Velocidad (si la entidad es un personaje o un cuerpo)."""
        return self.entity.velocity

    @velocity.setter
    def velocity(self, value):
        self.entity.velocity = value

    @property
    def name(self):
        """Nombre de la entidad."""
        return self.entity.name

    def has_tag(self, tag: str) -> bool:
        """¿La entidad tiene esa etiqueta?"""
        return self.entity.has_tag(tag)

    def destroy(self) -> None:
        """Destruye la entidad de este script."""
        self.entity.destroy()

    # Eventos: por defecto no hacen nada.
    def on_start(self):
        pass

    def on_update(self, dt):
        pass

    def on_fixed_update(self, dt):
        pass

    def on_collision(self, other):
        pass

    def on_collision_end(self, other):
        pass

    def on_destroy(self):
        pass

    def __repr__(self):
        entity = self.__dict__.get("_entity")
        return f"<{type(self).__name__} de {entity!r}>"


# --- Uso interno del motor ----------------------------------------------------------

_HOOKS = (
    "on_start",
    "on_update",
    "on_fixed_update",
    "on_collision",
    "on_collision_end",
    "on_destroy",
)

_root = None
_root_dir = None
_project_paths = []


def _set_root(root):
    """Carpeta del proyecto: se añade (con ``scripts/``) a la ruta de importación."""
    global _root, _root_dir
    _unload_user_modules()
    for p in _project_paths:
        while p in sys.path:
            sys.path.remove(p)
    _project_paths.clear()
    _root = os.path.normcase(os.path.abspath(root))
    _root_dir = os.path.abspath(root)
    for p in (os.path.join(root, "scripts"), root):
        sys.path.insert(0, p)
        _project_paths.append(p)
    importlib.invalidate_caches()


def _is_user_file(filename):
    if not _root or not filename or filename.startswith("<"):
        return False
    return os.path.normcase(os.path.abspath(filename)).startswith(_root + os.sep)


def _rel(filename):
    try:
        return os.path.relpath(filename, _root).replace("\\", "/")
    except ValueError:
        return filename


def _hooks(cls):
    """Qué eventos define la clase (bits en el mismo orden que el motor)."""
    bits = 0
    for i, name in enumerate(_HOOKS):
        if getattr(cls, name, None) is not getattr(Script, name):
            bits |= 1 << i
    return bits


def _resolve(path):
    """``"jugador.Jugador"`` → la clase. ``"jugador"`` → la única clase Script del archivo."""
    if not isinstance(path, str) or not path:
        raise TypeError(f"se esperaba el nombre de un script, como \"jugador.Jugador\", no {path!r}")
    parts = path.split(".")
    if len(parts) > 1 and parts[-1][:1].isupper():
        module_name, class_name = ".".join(parts[:-1]), parts[-1]
    else:
        module_name, class_name = path, None
    file_hint = "scripts/" + module_name.replace(".", "/") + ".py"
    try:
        module = importlib.import_module(module_name)
    except ModuleNotFoundError as e:
        if e.name == module_name or module_name.startswith(f"{e.name}."):
            raise ModuleNotFoundError(
                f"no encuentro el script '{module_name}': crea el archivo {file_hint}"
            ) from None
        raise
    if class_name:
        cls = getattr(module, class_name, None)
        if cls is None:
            raise AttributeError(f"{file_hint} no tiene ninguna clase llamada {class_name}")
        return cls
    found = [
        v
        for v in vars(module).values()
        if isinstance(v, type) and issubclass(v, Script) and v is not Script and v.__module__ == module.__name__
    ]
    if len(found) == 1:
        return found[0]
    if not found:
        raise TypeError(f"{file_hint} no tiene ninguna clase que herede de Script")
    names = ", ".join(f"{module_name}.{c.__name__}" for c in found)
    raise TypeError(f"{file_hint} tiene varias clases Script; indica cuál: {names}")


def _create(cls, entity, fields):
    """Crea el script de una entidad y le pone los valores de sus campos."""
    if isinstance(cls, str):
        cls = _resolve(cls)
    if not (isinstance(cls, type) and issubclass(cls, Script)):
        raise TypeError(f"{cls!r} no es un script: debe ser una clase que herede de Script")
    obj = cls.__new__(cls)
    obj.__dict__["_entity"] = entity
    obj.__init__()
    for key, value in dict(fields).items():
        if key.startswith("_") or not hasattr(cls, key):
            raise AttributeError(
                f"el script {cls.__name__} no tiene el campo '{key}'. "
                f"Declara el campo en la clase, por ejemplo:  {key} = {value!r}"
            )
        default = getattr(cls, key)
        if isinstance(default, Vec2) and isinstance(value, (list, tuple)):
            value = Vec2(*value)
        setattr(obj, key, value)
    return obj


def _unload_user_modules():
    """Olvida los módulos del proyecto para que el próximo import lea el disco."""
    for name, module in list(sys.modules.items()):
        if _is_user_file(getattr(module, "__file__", None)):
            del sys.modules[name]
    importlib.invalidate_caches()


def _swap_class(obj):
    """Cambia la clase de un script por la versión recién cargada (conserva su estado)."""
    cls = type(obj)
    module = importlib.import_module(cls.__module__)
    new = module
    for part in cls.__qualname__.split("."):
        new = getattr(new, part, None)
        if new is None:
            return False
    if new is not cls and isinstance(new, type) and issubclass(new, Script):
        obj.__class__ = new
        return True
    return False


# --- Modo aula: límite de tiempo y módulos permitidos ------------------------------


class ScriptTimeout(BaseException):
    """Un script tardó demasiado en un cuadro (seguramente, un bucle infinito).

    Hereda de ``BaseException`` para que un ``except Exception`` no la oculte."""


_time_limit = 0.0


def _timeout_signal():
    import signal

    return getattr(signal, "SIGBREAK", None) or signal.SIGUSR2


def _install_time_limit(seconds):
    """Prepara la interrupción de scripts lentos. ``False`` si no se puede
    (Python no arrancó en este hilo)."""
    import signal

    global _time_limit
    _time_limit = seconds
    try:
        signal.signal(_timeout_signal(), _on_time_limit)
    except ValueError:
        return False
    return True


def _on_time_limit(signum, frame):
    if _scripts_running():
        raise ScriptTimeout(
            f"el script lleva más de {_time_limit:g} s sin terminar este cuadro y se ha detenido"
        )


def _interrupt():
    import _thread

    _thread.interrupt_main(_timeout_signal())


_import_original = None
_allowed_modules = None


def _set_allowed_modules(modules):
    """Modo aula: solo se pueden importar estos módulos (además de ``motor`` y
    los scripts del proyecto). ``None``: todos."""
    import builtins

    global _import_original, _allowed_modules
    if modules is None:
        _allowed_modules = None
        return
    if _import_original is None:
        _import_original = builtins.__import__
        builtins.__import__ = _guarded_import
    _allowed_modules = set(modules) | {"motor"}


def _is_project_module(top):
    if not _root:
        return False
    for base in (os.path.join(_root, "scripts"), _root):
        if os.path.isfile(os.path.join(base, top + ".py")) or os.path.isdir(os.path.join(base, top)):
            return True
    return False


def _guarded_import(name, globals=None, locals=None, fromlist=(), level=0):
    if (
        _allowed_modules is not None
        and level == 0
        and globals is not None
        and _is_user_file(globals.get("__file__"))
    ):
        top = name.partition(".")[0]
        if top not in _allowed_modules and not _is_project_module(top):
            allowed = ", ".join(sorted(_allowed_modules))
            raise ImportError(
                f"en esta clase no se usa el módulo '{top}'. Se pueden usar: {allowed} "
                "y los scripts del proyecto"
            )
    return _import_original(name, globals, locals, fromlist, level)


class _PrintCapture:
    """Sustituye a ``sys.stdout`` cuando la salida estándar no es para el
    juego (por ejemplo, en el servidor MCP): guarda cada línea de ``print()``."""

    def __init__(self):
        self.lines = []
        self._partial = ""

    def write(self, text):
        self._partial += text
        *done, self._partial = self._partial.split("\n")
        self.lines.extend(done)
        return len(text)

    def flush(self):
        pass

    def isatty(self):
        return False


def _capture_prints():
    if not isinstance(sys.stdout, _PrintCapture):
        sys.stdout = _PrintCapture()


def _take_prints():
    out = sys.stdout
    if not isinstance(out, _PrintCapture):
        return []
    lines, out.lines = out.lines, []
    if out._partial:
        lines.append(out._partial)
        out._partial = ""
    return lines


def _script_info(obj):
    """Clase y campos públicos de un script (los que se pueden pasar a JSON)."""
    cls = type(obj)
    fields = {}
    for klass in reversed(cls.__mro__):
        if klass in (object, Script):
            continue
        for key, value in vars(klass).items():
            if not key.startswith("_") and not callable(value) and not isinstance(
                value, (property, staticmethod, classmethod)
            ):
                fields[key] = value
    fields.update((k, v) for k, v in vars(obj).items() if not k.startswith("_"))
    safe = {}
    for key, value in fields.items():
        try:
            safe[key] = json.loads(_to_json(value))
        except (TypeError, ValueError):
            safe[key] = repr(value)
    return f"{cls.__module__}.{cls.__qualname__}", json.dumps(safe)


def _runtime_info():
    """Dónde está este Python: lo usa ``motor export`` para copiarlo junto al juego."""
    import sysconfig

    library = ""
    if os.name == "nt":
        import _winapi

        library = _winapi.GetModuleFileName(sys.dllhandle)
    else:
        try:
            with open("/proc/self/maps") as maps:
                for line in maps:
                    if "libpython" in line:
                        library = line.split(None, 5)[-1].strip()
                        break
        except OSError:
            pass
    return (
        sys.version_info[0],
        sys.version_info[1],
        library,
        sysconfig.get_paths()["stdlib"],
        sys.base_prefix,
    )


def _json_default(o):
    if isinstance(o, Vec2):
        return [o.x, o.y]
    if isinstance(o, (set, tuple)):
        return list(o)
    raise TypeError(f"{type(o).__name__} no se puede guardar (solo números, textos, listas, diccionarios y Vec2)")


def _to_json(obj):
    return json.dumps(obj, default=_json_default)


_HINTS = {
    "NameError": "ese nombre no existe. ¿Está bien escrito (mayúsculas incluidas)? "
    "¿Falta importarlo (from motor import ...) o crearlo antes de usarlo?",
    "AttributeError": "ese objeto no tiene ese atributo o método. Revisa cómo se escribe: "
    "la lista de lo que existe está en typings/motor.pyi.",
    "TypeError": "un valor no es del tipo esperado (por ejemplo, sumar un número y un texto) "
    "o sobran/faltan argumentos al llamar a una función.",
    "SyntaxError": "Python no entiende esa línea: revisa paréntesis, comillas y los dos "
    "puntos (:) al final de if, for, def y class.",
    "IndentationError": "la sangría (los espacios al principio de la línea) no cuadra. "
    "Usa 4 espacios por nivel.",
    "ZeroDivisionError": "se dividió entre cero.",
    "IndexError": "se pidió una posición que no existe en la lista.",
    "KeyError": "esa clave no existe en el diccionario.",
    "RecursionError": "una función se llama a sí misma sin parar.",
    "UnboundLocalError": "se usa una variable antes de darle valor dentro de la función. "
    "Si es un campo del script, escribe self.nombre.",
    "ScriptTimeout": "seguramente es un bucle que nunca termina: revisa la condición del "
    "while (algo dentro del bucle tiene que hacer que deje de cumplirse). Recuerda que "
    "on_update ya se repite en cada cuadro: no hace falta un while para que algo se mueva.",
}


# Mensajes de sintaxis de Python más comunes, en español (patrón, traducción).
_SYNTAX_ES = [
    (r"invalid syntax\. Perhaps you forgot a comma\?", "Python no entiende esta línea: ¿falta una coma?"),
    (r"invalid syntax\. Maybe you meant '==' or ':=' instead of '='\?",
     "no se puede usar '=' aquí: para comparar se escribe '=='"),
    (r"invalid syntax", "Python no entiende esta línea"),
    (r"expected ':'", "falta ':' al final de la línea"),
    (r"expected '(.+)'", r"falta '\1'"),
    (r"'(.)' was never closed", r"el '\1' nunca se cierra"),
    (r"unmatched '(.)'", r"sobra un '\1' (no hay ninguno abierto)"),
    (r"closing parenthesis '(.)' does not match opening parenthesis '(.)'.*",
     r"el '\1' no corresponde con el '\2' que se abrió"),
    (r"unterminated triple-quoted string literal.*", "faltan las comillas triples que cierran el texto"),
    (r"unterminated string literal.*", "faltan las comillas que cierran el texto"),
    (r"unexpected indent", "sangría inesperada: esta línea tiene espacios de más al principio"),
    (r"expected an indented block after '(\w+)' statement on line (\d+)",
     r"falta sangría: lo que va dentro del '\1' de la línea \2 lleva 4 espacios más"),
    (r"expected an indented block after function definition on line (\d+)",
     r"falta sangría: el cuerpo de la función (línea \1) lleva 4 espacios más"),
    (r"expected an indented block after class definition on line (\d+)",
     r"falta sangría: el contenido de la clase (línea \1) lleva 4 espacios más"),
    (r"expected an indented block.*", "falta sangría: el bloque lleva 4 espacios más"),
    (r"unindent does not match any outer indentation level",
     "la sangría no coincide con ninguna anterior: usa múltiplos de 4 espacios"),
    (r"inconsistent use of tabs and spaces in indentation",
     "se mezclan tabuladores y espacios en la sangría"),
    (r"invalid character '(.)' \(U\+\w+\)", r"carácter no válido: '\1'"),
    (r"invalid decimal literal", "número mal escrito (¿una letra pegada a un número?)"),
    (r"Missing parentheses in call to 'print'.*", "faltan paréntesis: se escribe print(...)"),
    (r"'return' outside function", "'return' solo puede ir dentro de una función"),
    (r"cannot assign to (.+?)(?: here)?\. Maybe you meant '==' instead of '='\?",
     "no se puede asignar aquí: para comparar se escribe '=='"),
    (r"cannot assign to (.+)", r"no se puede asignar a \1"),
]


def _check_source(source, filename):
    """Compila sin ejecutar. Devuelve ``None`` o ``(línea, columna, mensaje)``."""
    import re

    try:
        compile(source, filename, "exec", dont_inherit=True)
    except SyntaxError as e:
        msg = e.msg or "error de sintaxis"
        for pattern, spanish in _SYNTAX_ES:
            if re.fullmatch(pattern, msg):
                msg = re.sub(pattern, spanish, msg)
                break
        return (e.lineno or 1, e.offset or 0, msg)
    except ValueError as e:
        return (1, 0, str(e))
    return None


def _format_error(exc):
    """Explica un error mostrando solo las líneas de los archivos del proyecto."""
    lines = []
    if isinstance(exc, SyntaxError) and _is_user_file(exc.filename):
        lines.append(f"{_rel(exc.filename)}, línea {exc.lineno}:")
        if exc.text:
            text = exc.text.rstrip("\n")
            lines.append("    " + text.strip())
        lines.append(f"{type(exc).__name__}: {exc.msg}")
    else:
        frames = [f for f in traceback.extract_tb(exc.__traceback__) if _is_user_file(f.filename)]
        for f in frames[-6:]:
            lines.append(f"{_rel(f.filename)}, línea {f.lineno}, en {f.name}:")
            if f.line:
                lines.append("    " + f.line.strip())
        # format_exception_only añade sugerencias ("Did you mean: 'velocidad'?").
        last = "".join(traceback.format_exception_only(type(exc), exc)).strip()
        last = last.replace("motor.ScriptTimeout:", "ScriptTimeout:")
        lines.append(last.replace("Did you mean:", "¿Quisiste decir"))
    hint = _HINTS.get(type(exc).__name__)
    if hint:
        lines.append("")
        lines.append("Pista: " + hint)
    return "\n".join(lines)
