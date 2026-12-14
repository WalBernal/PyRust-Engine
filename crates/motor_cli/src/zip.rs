//! Escritor mínimo de archivos `.zip` (comprimidos con *deflate*): para la
//! biblioteca estándar de Python de los juegos exportados y para entregar el
//! juego en un solo archivo.

use std::io::{self, Seek, Write};
use std::time::{SystemTime, UNIX_EPOCH};

use flate2::Compression;
use flate2::write::DeflateEncoder;

struct Entry {
    name: String,
    crc: u32,
    compressed: u32,
    size: u32,
    offset: u32,
    method: u16,
    executable: bool,
}

/// Va añadiendo archivos y, al terminar, escribe el índice.
pub struct ZipWriter<W: Write + Seek> {
    out: W,
    entries: Vec<Entry>,
    time: u16,
    date: u16,
}

fn too_big() -> io::Error {
    io::Error::other("el .zip superaría 4 GB")
}

impl<W: Write + Seek> ZipWriter<W> {
    /// Empieza un `.zip` en `out`.
    pub fn new(out: W) -> Self {
        let (time, date) = dos_time(SystemTime::now());
        Self {
            out,
            entries: Vec::new(),
            time,
            date,
        }
    }

    /// Añade un archivo. `name` usa `/` para separar carpetas.
    pub fn add(&mut self, name: &str, data: &[u8], executable: bool) -> io::Result<()> {
        let offset = u32::try_from(self.out.stream_position()?).map_err(|_| too_big())?;
        let mut hasher = crc32fast::Hasher::new();
        hasher.update(data);
        let crc = hasher.finalize();
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(data)?;
        let deflated = encoder.finish()?;
        // Lo que no se comprime (PNG, OGG...) se guarda tal cual.
        let (method, body) = if deflated.len() < data.len() {
            (8u16, deflated.as_slice())
        } else {
            (0u16, data)
        };
        let size = u32::try_from(data.len()).map_err(|_| too_big())?;
        let compressed = u32::try_from(body.len()).map_err(|_| too_big())?;
        let name_len = u16::try_from(name.len()).map_err(|_| io::Error::other("nombre largo"))?;
        let mut header = Vec::with_capacity(30 + name.len());
        header.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        header.extend_from_slice(&20u16.to_le_bytes()); // versión necesaria
        header.extend_from_slice(&(1u16 << 11).to_le_bytes()); // nombres en UTF-8
        header.extend_from_slice(&method.to_le_bytes());
        header.extend_from_slice(&self.time.to_le_bytes());
        header.extend_from_slice(&self.date.to_le_bytes());
        header.extend_from_slice(&crc.to_le_bytes());
        header.extend_from_slice(&compressed.to_le_bytes());
        header.extend_from_slice(&size.to_le_bytes());
        header.extend_from_slice(&name_len.to_le_bytes());
        header.extend_from_slice(&0u16.to_le_bytes());
        header.extend_from_slice(name.as_bytes());
        self.out.write_all(&header)?;
        self.out.write_all(body)?;
        self.entries.push(Entry {
            name: name.to_owned(),
            crc,
            compressed,
            size,
            offset,
            method,
            executable,
        });
        Ok(())
    }

    /// Escribe el índice y devuelve el destino.
    pub fn finish(mut self) -> io::Result<W> {
        let start = u32::try_from(self.out.stream_position()?).map_err(|_| too_big())?;
        for e in &self.entries {
            let mut h = Vec::with_capacity(46 + e.name.len());
            h.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            // Creado en Unix (3) para que se conserven los permisos de ejecución.
            h.extend_from_slice(&((3u16 << 8) | 20).to_le_bytes());
            h.extend_from_slice(&20u16.to_le_bytes());
            h.extend_from_slice(&(1u16 << 11).to_le_bytes());
            h.extend_from_slice(&e.method.to_le_bytes());
            h.extend_from_slice(&self.time.to_le_bytes());
            h.extend_from_slice(&self.date.to_le_bytes());
            h.extend_from_slice(&e.crc.to_le_bytes());
            h.extend_from_slice(&e.compressed.to_le_bytes());
            h.extend_from_slice(&e.size.to_le_bytes());
            h.extend_from_slice(&(e.name.len() as u16).to_le_bytes());
            h.extend_from_slice(&[0; 8]); // extra, comentario, disco, atributos internos
            let mode: u32 = if e.executable { 0o100_755 } else { 0o100_644 };
            h.extend_from_slice(&(mode << 16).to_le_bytes());
            h.extend_from_slice(&e.offset.to_le_bytes());
            h.extend_from_slice(e.name.as_bytes());
            self.out.write_all(&h)?;
        }
        let end = u32::try_from(self.out.stream_position()?).map_err(|_| too_big())?;
        let count = u16::try_from(self.entries.len())
            .map_err(|_| io::Error::other("demasiados archivos"))?;
        let mut h = Vec::with_capacity(22);
        h.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        h.extend_from_slice(&[0; 4]); // discos
        h.extend_from_slice(&count.to_le_bytes());
        h.extend_from_slice(&count.to_le_bytes());
        h.extend_from_slice(&(end - start).to_le_bytes());
        h.extend_from_slice(&start.to_le_bytes());
        h.extend_from_slice(&0u16.to_le_bytes());
        self.out.write_all(&h)?;
        self.out.flush()?;
        Ok(self.out)
    }
}

/// Hora y fecha en el formato de MS-DOS que usan los `.zip` (hora UTC).
fn dos_time(now: SystemTime) -> (u16, u16) {
    let secs = now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Días desde 1970 → fecha civil (algoritmo de Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let year = year.clamp(1980, 2107);
    let time = ((rem / 3600) << 11) | (((rem % 3600) / 60) << 5) | ((rem % 60) / 2);
    let date = ((year - 1980) << 9) | (month << 5) | day;
    (time as u16, date as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fecha_dos() {
        // 2024-03-01 12:34:56 UTC
        let t = UNIX_EPOCH + std::time::Duration::from_secs(1_709_296_496);
        let (time, date) = dos_time(t);
        assert_eq!(date >> 9, 2024 - 1980);
        assert_eq!((date >> 5) & 0xF, 3);
        assert_eq!(date & 0x1F, 1);
        assert_eq!(time >> 11, 12);
        assert_eq!((time >> 5) & 0x3F, 34);
    }

    #[test]
    fn escribe_un_zip_legible() {
        let mut zip = ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.add("hola.txt", "hola hola hola hola hola".as_bytes(), false)
            .unwrap();
        zip.add("carpeta/año.bin", &[1, 2, 3], true).unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        assert_eq!(&bytes[..4], b"PK\x03\x04");
        let end = bytes.len() - 22;
        assert_eq!(&bytes[end..end + 4], b"PK\x05\x06");
        assert_eq!(u16::from_le_bytes([bytes[end + 10], bytes[end + 11]]), 2);
    }
}
