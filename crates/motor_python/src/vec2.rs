//! `Vec2` de Python: un vector 2D inmutable con operaciones de aritmética.
//!
//! Se guarda en `f64` para que Python muestre `0.1` y no `0.10000000149`.
//! Las funciones del motor aceptan también tuplas `(x, y)` donde se espera un
//! `Vec2` (ver [`V2`]).

use std::hash::{Hash, Hasher};

use motor_core::math::Vec2;
use pyo3::exceptions::{PyIndexError, PyTypeError, PyZeroDivisionError};
use pyo3::prelude::*;
use pyo3::types::PyAny;

/// Vector 2D de Python.
#[pyclass(frozen, name = "Vec2", module = "motor")]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PyVec2 {
    x: f64,
    y: f64,
}

impl Hash for PyVec2 {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // 0.0 y -0.0 son iguales, así que deben tener el mismo hash.
        (self.x + 0.0).to_bits().hash(state);
        (self.y + 0.0).to_bits().hash(state);
    }
}

impl PyVec2 {
    pub(crate) fn new_f64(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub(crate) fn from_vec(v: Vec2) -> Self {
        // Redondeo a 5 decimales para que los valores que vienen de f32 se
        // vean limpios en Python (`2.3` en lugar de `2.299999952316284`).
        let clean = |a: f32| {
            let a = f64::from(a);
            let r = (a * 1e5).round() / 1e5;
            if (r - a).abs() < 1e-4 { r } else { a }
        };
        Self {
            x: clean(v.x),
            y: clean(v.y),
        }
    }

    pub(crate) fn to_vec(self) -> Vec2 {
        Vec2::new(self.x as f32, self.y as f32)
    }

    fn length_f(&self) -> f64 {
        self.x.hypot(self.y)
    }
}

/// Algo que se puede usar como vector: un `Vec2` o una secuencia `(x, y)`.
#[derive(Debug, Clone, Copy)]
pub struct V2(pub PyVec2);

impl V2 {
    pub(crate) fn vec(self) -> Vec2 {
        self.0.to_vec()
    }
}

impl<'py> FromPyObject<'_, 'py> for V2 {
    type Error = PyErr;

    fn extract(obj: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(v) = obj.cast::<PyVec2>() {
            return Ok(V2(*v.get()));
        }
        if !obj.is_instance_of::<pyo3::types::PyString>()
            && let Ok((x, y)) = obj.extract::<(f64, f64)>()
        {
            return Ok(V2(PyVec2 { x, y }));
        }
        Err(PyTypeError::new_err(format!(
            "se esperaba un Vec2 o una tupla (x, y), pero llegó {}",
            describe(&obj)
        )))
    }
}

/// Describe un valor de Python para un mensaje de error: `int (5)`.
pub(crate) fn describe(obj: &Bound<'_, PyAny>) -> String {
    let ty = obj
        .get_type()
        .name()
        .map_or_else(|_| "?".to_owned(), |n| n.to_string());
    let repr = obj
        .repr()
        .map_or_else(|_| "?".to_owned(), |r| r.to_string());
    let repr: String = repr.chars().take(40).collect();
    format!("{ty} ({repr})")
}

/// Extrae un número o explica qué llegó en su lugar.
fn number(obj: &Bound<'_, PyAny>, what: &str) -> PyResult<f64> {
    obj.extract::<f64>().map_err(|_| {
        PyTypeError::new_err(format!(
            "la {what} de un Vec2 debe ser un número, pero llegó {}",
            describe(obj)
        ))
    })
}

fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{v:.0}")
    } else {
        format!("{v}")
    }
}

/// Lado derecho de una operación: escalar o vector.
enum Operand {
    Scalar(f64),
    Vector(PyVec2),
}

fn operand(other: &Bound<'_, PyAny>) -> Option<Operand> {
    if let Ok(v) = other.cast::<PyVec2>() {
        return Some(Operand::Vector(*v.get()));
    }
    if other.is_instance_of::<pyo3::types::PyBool>() {
        return None;
    }
    if let Ok(s) = other.extract::<f64>() {
        return Some(Operand::Scalar(s));
    }
    if (other.is_instance_of::<pyo3::types::PyTuple>()
        || other.is_instance_of::<pyo3::types::PyList>())
        && let Ok((x, y)) = other.extract::<(f64, f64)>()
    {
        return Some(Operand::Vector(PyVec2 { x, y }));
    }
    None
}

fn not_implemented(py: Python<'_>) -> Py<PyAny> {
    py.NotImplemented()
}

fn wrap(py: Python<'_>, v: PyVec2) -> PyResult<Py<PyAny>> {
    Ok(Py::new(py, v)?.into_any())
}

#[pymethods]
impl PyVec2 {
    /// `Vec2(x, y)`, `Vec2()` (cero) o `Vec2(otro)` con un Vec2 o una tupla.
    #[new]
    #[pyo3(signature = (x = None, y = None))]
    fn py_new(x: Option<&Bound<'_, PyAny>>, y: Option<f64>) -> PyResult<Self> {
        match (x, y) {
            (None, None) => Ok(Self::default()),
            (Some(x), Some(y)) => Ok(Self {
                x: number(x, "x")?,
                y,
            }),
            (Some(x), None) => {
                if let Ok(n) = x.extract::<f64>() {
                    return Err(PyTypeError::new_err(format!(
                        "Vec2 necesita dos números (x, y), pero solo llegó uno: {}",
                        fmt_num(n)
                    )));
                }
                Ok(x.extract::<V2>()?.0)
            }
            (None, Some(_)) => Err(PyTypeError::new_err("Vec2 necesita también la x")),
        }
    }

    /// Componente horizontal.
    #[getter]
    fn x(&self) -> f64 {
        self.x
    }

    /// Componente vertical (hacia arriba).
    #[getter]
    fn y(&self) -> f64 {
        self.y
    }

    #[classattr]
    #[pyo3(name = "ZERO")]
    fn zero() -> Self {
        Self { x: 0.0, y: 0.0 }
    }

    #[classattr]
    #[pyo3(name = "ONE")]
    fn one() -> Self {
        Self { x: 1.0, y: 1.0 }
    }

    #[classattr]
    #[pyo3(name = "UP")]
    fn up() -> Self {
        Self { x: 0.0, y: 1.0 }
    }

    #[classattr]
    #[pyo3(name = "DOWN")]
    fn down() -> Self {
        Self { x: 0.0, y: -1.0 }
    }

    #[classattr]
    #[pyo3(name = "LEFT")]
    fn left() -> Self {
        Self { x: -1.0, y: 0.0 }
    }

    #[classattr]
    #[pyo3(name = "RIGHT")]
    fn right() -> Self {
        Self { x: 1.0, y: 0.0 }
    }

    /// Vector de longitud 1 que apunta en `degrees` (0 = derecha, 90 = arriba).
    #[staticmethod]
    fn from_angle(degrees: f64) -> Self {
        let r = degrees.to_radians();
        Self {
            x: r.cos(),
            y: r.sin(),
        }
    }

    /// Longitud del vector.
    fn length(&self) -> f64 {
        self.length_f()
    }

    /// Longitud al cuadrado (más rápida; útil para comparar distancias).
    fn length_squared(&self) -> f64 {
        self.x * self.x + self.y * self.y
    }

    /// El mismo vector con longitud 1 (o `Vec2(0, 0)` si era cero).
    fn normalized(&self) -> Self {
        let len = self.length_f();
        if len <= f64::EPSILON {
            Self { x: 0.0, y: 0.0 }
        } else {
            Self {
                x: self.x / len,
                y: self.y / len,
            }
        }
    }

    /// Distancia hasta otro punto.
    fn distance_to(&self, other: V2) -> f64 {
        (other.0.x - self.x).hypot(other.0.y - self.y)
    }

    /// Dirección (longitud 1) hacia otro punto.
    fn direction_to(&self, other: V2) -> Self {
        Self {
            x: other.0.x - self.x,
            y: other.0.y - self.y,
        }
        .normalized()
    }

    /// Producto escalar.
    fn dot(&self, other: V2) -> f64 {
        self.x * other.0.x + self.y * other.0.y
    }

    /// Ángulo en grados (0 = derecha, 90 = arriba).
    fn angle(&self) -> f64 {
        self.y.atan2(self.x).to_degrees()
    }

    /// El vector girado `degrees` grados (positivo = antihorario).
    fn rotated(&self, degrees: f64) -> Self {
        let (s, c) = degrees.to_radians().sin_cos();
        Self {
            x: self.x * c - self.y * s,
            y: self.x * s + self.y * c,
        }
    }

    /// Interpolación lineal: `t = 0` → este vector, `t = 1` → `other`.
    fn lerp(&self, other: V2, t: f64) -> Self {
        Self {
            x: self.x + (other.0.x - self.x) * t,
            y: self.y + (other.0.y - self.y) * t,
        }
    }

    /// El vector con la longitud limitada a `max_length`.
    fn clamped(&self, max_length: f64) -> Self {
        let len = self.length_f();
        if len > max_length && len > 0.0 {
            let k = max_length / len;
            Self {
                x: self.x * k,
                y: self.y * k,
            }
        } else {
            *self
        }
    }

    fn __add__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        match operand(other) {
            Some(Operand::Vector(o)) => wrap(py, Self::new_f64(self.x + o.x, self.y + o.y)),
            _ => Ok(not_implemented(py)),
        }
    }

    fn __radd__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        self.__add__(py, other)
    }

    fn __sub__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        match operand(other) {
            Some(Operand::Vector(o)) => wrap(py, Self::new_f64(self.x - o.x, self.y - o.y)),
            _ => Ok(not_implemented(py)),
        }
    }

    fn __rsub__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        match operand(other) {
            Some(Operand::Vector(o)) => wrap(py, Self::new_f64(o.x - self.x, o.y - self.y)),
            _ => Ok(not_implemented(py)),
        }
    }

    fn __mul__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        match operand(other) {
            Some(Operand::Scalar(s)) => wrap(py, Self::new_f64(self.x * s, self.y * s)),
            Some(Operand::Vector(o)) => wrap(py, Self::new_f64(self.x * o.x, self.y * o.y)),
            None => Ok(not_implemented(py)),
        }
    }

    fn __rmul__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        self.__mul__(py, other)
    }

    fn __truediv__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        match operand(other) {
            Some(Operand::Scalar(s)) => {
                if s == 0.0 {
                    return Err(PyZeroDivisionError::new_err(
                        "no se puede dividir un Vec2 entre 0",
                    ));
                }
                wrap(py, Self::new_f64(self.x / s, self.y / s))
            }
            Some(Operand::Vector(o)) => {
                if o.x == 0.0 || o.y == 0.0 {
                    return Err(PyZeroDivisionError::new_err("no se puede dividir entre 0"));
                }
                wrap(py, Self::new_f64(self.x / o.x, self.y / o.y))
            }
            None => Ok(not_implemented(py)),
        }
    }

    fn __neg__(&self) -> Self {
        Self::new_f64(-self.x, -self.y)
    }

    fn __pos__(&self) -> Self {
        *self
    }

    fn __abs__(&self) -> f64 {
        self.length_f()
    }

    fn __bool__(&self) -> bool {
        self.x != 0.0 || self.y != 0.0
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        match operand(other) {
            Some(Operand::Vector(o)) => *self == o,
            _ => false,
        }
    }

    fn __hash__(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.hash(&mut h);
        h.finish()
    }

    fn __len__(&self) -> usize {
        2
    }

    fn __getitem__(&self, index: isize) -> PyResult<f64> {
        match index {
            0 | -2 => Ok(self.x),
            1 | -1 => Ok(self.y),
            _ => Err(PyIndexError::new_err(
                "un Vec2 solo tiene los índices 0 (x) y 1 (y)",
            )),
        }
    }

    fn __repr__(&self) -> String {
        format!("Vec2({}, {})", fmt_num(self.x), fmt_num(self.y))
    }

    fn __reduce__(&self, py: Python<'_>) -> PyResult<(Py<PyAny>, (f64, f64))> {
        Ok((
            py.get_type::<PyVec2>().into_any().unbind(),
            (self.x, self.y),
        ))
    }
}
