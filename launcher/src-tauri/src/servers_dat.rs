//! Lista de «Multijugador» del juego (`servers.dat`, NBT sin comprimir).
//!
//! Aureus agrega arriba los servidores oficiales de la red y respeta los que
//! el jugador agregó a mano. Recuerda qué direcciones puso él mismo para poder
//! quitarlas si el owner cambia la dirección o retira un servidor.

use std::{fs, path::Path};

const FILE_NAME: &str = "servers.dat";
const MANAGED_FILE: &str = "aureus-servers.json";
const MAX_DEPTH: usize = 32;
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
enum Tag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<i8>),
    String(String),
    List(u8, Vec<Tag>),
    Compound(Vec<(String, Tag)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl Tag {
    fn id(&self) -> u8 {
        match self {
            Tag::Byte(_) => 1,
            Tag::Short(_) => 2,
            Tag::Int(_) => 3,
            Tag::Long(_) => 4,
            Tag::Float(_) => 5,
            Tag::Double(_) => 6,
            Tag::ByteArray(_) => 7,
            Tag::String(_) => 8,
            Tag::List(..) => 9,
            Tag::Compound(_) => 10,
            Tag::IntArray(_) => 11,
            Tag::LongArray(_) => 12,
        }
    }

    fn get(&self, key: &str) -> Option<&Tag> {
        match self {
            Tag::Compound(entries) => entries
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, tag)| tag),
            _ => None,
        }
    }

    fn set(&mut self, key: &str, value: Tag) {
        if let Tag::Compound(entries) = self {
            match entries.iter_mut().find(|(name, _)| name == key) {
                Some(entry) => entry.1 = value,
                None => entries.push((key.to_string(), value)),
            }
        }
    }
}

// ---- Lectura -------------------------------------------------------------

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let end = self
            .at
            .checked_add(count)
            .filter(|end| *end <= self.bytes.len());
        let end = end.ok_or("servers.dat está incompleto")?;
        let slice = &self.bytes[self.at..end];
        self.at = end;
        Ok(slice)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N], String> {
        Ok(self.take(N)?.try_into().expect("longitud fija"))
    }
    fn length(&mut self) -> Result<usize, String> {
        let value = i32::from_be_bytes(self.array()?);
        let value = usize::try_from(value).map_err(|_| "Longitud negativa en servers.dat")?;
        if value > self.bytes.len() {
            return Err("Longitud imposible en servers.dat".into());
        }
        Ok(value)
    }
    fn string(&mut self) -> Result<String, String> {
        let length = u16::from_be_bytes(self.array()?) as usize;
        decode_modified_utf8(self.take(length)?)
    }

    fn payload(&mut self, id: u8, depth: usize) -> Result<Tag, String> {
        if depth > MAX_DEPTH {
            return Err("servers.dat demasiado anidado".into());
        }
        Ok(match id {
            1 => Tag::Byte(self.u8()? as i8),
            2 => Tag::Short(i16::from_be_bytes(self.array()?)),
            3 => Tag::Int(i32::from_be_bytes(self.array()?)),
            4 => Tag::Long(i64::from_be_bytes(self.array()?)),
            5 => Tag::Float(f32::from_be_bytes(self.array()?)),
            6 => Tag::Double(f64::from_be_bytes(self.array()?)),
            7 => {
                let length = self.length()?;
                Tag::ByteArray(self.take(length)?.iter().map(|byte| *byte as i8).collect())
            }
            8 => Tag::String(self.string()?),
            9 => {
                let element = self.u8()?;
                let length = self.length()?;
                let mut items = Vec::new();
                for _ in 0..length {
                    items.push(self.payload(element, depth + 1)?);
                }
                Tag::List(element, items)
            }
            10 => {
                let mut entries = Vec::new();
                loop {
                    let id = self.u8()?;
                    if id == 0 {
                        break;
                    }
                    let name = self.string()?;
                    entries.push((name, self.payload(id, depth + 1)?));
                }
                Tag::Compound(entries)
            }
            11 => {
                let length = self.length()?;
                let mut items = Vec::new();
                for _ in 0..length {
                    items.push(i32::from_be_bytes(self.array()?));
                }
                Tag::IntArray(items)
            }
            12 => {
                let length = self.length()?;
                let mut items = Vec::new();
                for _ in 0..length {
                    items.push(i64::from_be_bytes(self.array()?));
                }
                Tag::LongArray(items)
            }
            other => return Err(format!("Etiqueta NBT desconocida: {other}")),
        })
    }
}

fn parse(bytes: &[u8]) -> Result<Tag, String> {
    let mut reader = Reader { bytes, at: 0 };
    if reader.u8()? != 10 {
        return Err("servers.dat no empieza con un compuesto".into());
    }
    reader.string()?;
    reader.payload(10, 0)
}

/// Java guarda las cadenas en «UTF-8 modificado»: NUL en dos bytes y los
/// caracteres fuera del plano básico como pares sustitutos de 3 bytes cada uno.
fn decode_modified_utf8(bytes: &[u8]) -> Result<String, String> {
    let invalid = || "Texto no válido en servers.dat".to_string();
    let mut units = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let first = bytes[index] as u16;
        let continuation = |offset: usize| -> Result<u16, String> {
            match bytes.get(index + offset) {
                Some(byte) if byte & 0xC0 == 0x80 => Ok((byte & 0x3F) as u16),
                _ => Err(invalid()),
            }
        };
        if first < 0x80 {
            units.push(first);
            index += 1;
        } else if first & 0xE0 == 0xC0 {
            units.push(((first & 0x1F) << 6) | continuation(1)?);
            index += 2;
        } else if first & 0xF0 == 0xE0 {
            units.push(((first & 0x0F) << 12) | (continuation(1)? << 6) | continuation(2)?);
            index += 3;
        } else {
            return Err(invalid());
        }
    }
    String::from_utf16(&units).map_err(|_| invalid())
}

// ---- Escritura -----------------------------------------------------------

fn encode_modified_utf8(text: &str) -> Vec<u8> {
    let mut output = Vec::with_capacity(text.len());
    for unit in text.encode_utf16() {
        match unit {
            0x0001..=0x007F => output.push(unit as u8),
            0x0000 | 0x0080..=0x07FF => {
                output.push(0xC0 | (unit >> 6) as u8);
                output.push(0x80 | (unit & 0x3F) as u8);
            }
            _ => {
                output.push(0xE0 | (unit >> 12) as u8);
                output.push(0x80 | ((unit >> 6) & 0x3F) as u8);
                output.push(0x80 | (unit & 0x3F) as u8);
            }
        }
    }
    output
}

fn write_string(output: &mut Vec<u8>, text: &str) {
    let mut bytes = encode_modified_utf8(text);
    bytes.truncate(u16::MAX as usize);
    output.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
    output.extend_from_slice(&bytes);
}

fn write_payload(output: &mut Vec<u8>, tag: &Tag) {
    match tag {
        Tag::Byte(value) => output.push(*value as u8),
        Tag::Short(value) => output.extend_from_slice(&value.to_be_bytes()),
        Tag::Int(value) => output.extend_from_slice(&value.to_be_bytes()),
        Tag::Long(value) => output.extend_from_slice(&value.to_be_bytes()),
        Tag::Float(value) => output.extend_from_slice(&value.to_be_bytes()),
        Tag::Double(value) => output.extend_from_slice(&value.to_be_bytes()),
        Tag::ByteArray(items) => {
            output.extend_from_slice(&(items.len() as i32).to_be_bytes());
            output.extend(items.iter().map(|byte| *byte as u8));
        }
        Tag::String(text) => write_string(output, text),
        Tag::List(element, items) => {
            let element = items.first().map_or(*element, Tag::id);
            output.push(if items.is_empty() { 0 } else { element });
            output.extend_from_slice(&(items.len() as i32).to_be_bytes());
            for item in items {
                write_payload(output, item);
            }
        }
        Tag::Compound(entries) => {
            for (name, value) in entries {
                output.push(value.id());
                write_string(output, name);
                write_payload(output, value);
            }
            output.push(0);
        }
        Tag::IntArray(items) => {
            output.extend_from_slice(&(items.len() as i32).to_be_bytes());
            for item in items {
                output.extend_from_slice(&item.to_be_bytes());
            }
        }
        Tag::LongArray(items) => {
            output.extend_from_slice(&(items.len() as i32).to_be_bytes());
            for item in items {
                output.extend_from_slice(&item.to_be_bytes());
            }
        }
    }
}

fn serialize(root: &Tag) -> Vec<u8> {
    let mut output = vec![10];
    write_string(&mut output, "");
    write_payload(&mut output, root);
    output
}

// ---- Fusión --------------------------------------------------------------

/// Un servidor oficial que debe aparecer en la lista del juego.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfficialServer {
    pub name: String,
    pub address: String,
}

fn normalized(address: &str) -> String {
    crate::servers::ServerAddress::parse(address)
        .map(|parsed| parsed.display().to_ascii_lowercase())
        .unwrap_or_else(|_| address.trim().to_ascii_lowercase())
}

/// Pone los oficiales arriba, en orden. Conserva el icono y las preferencias
/// de un oficial que ya estaba; quita los que Aureus puso antes y ya no están.
fn merge(
    existing: Vec<Tag>,
    official: &[OfficialServer],
    previously_managed: &[String],
) -> Vec<Tag> {
    let address_of = |tag: &Tag| match tag.get("ip") {
        Some(Tag::String(ip)) => Some(normalized(ip)),
        _ => None,
    };
    let current: Vec<String> = official
        .iter()
        .map(|server| normalized(&server.address))
        .collect();
    let mut kept_player = Vec::new();
    let mut previous_official: Vec<(String, Tag)> = Vec::new();
    for tag in existing {
        match address_of(&tag) {
            Some(ip) if current.contains(&ip) => {
                if !previous_official.iter().any(|(seen, _)| *seen == ip) {
                    previous_official.push((ip, tag));
                }
            }
            Some(ip) if previously_managed.iter().any(|old| normalized(old) == ip) => {}
            _ => kept_player.push(tag),
        }
    }
    let mut merged = Vec::new();
    for (server, ip) in official.iter().zip(&current) {
        if merged
            .iter()
            .any(|tag| address_of(tag).as_deref() == Some(ip.as_str()))
        {
            continue;
        }
        let mut tag = previous_official
            .iter()
            .find(|(seen, _)| seen == ip)
            .map(|(_, tag)| tag.clone())
            .unwrap_or_else(|| Tag::Compound(Vec::new()));
        tag.set("name", Tag::String(server.name.clone()));
        tag.set("ip", Tag::String(server.address.trim().to_string()));
        if tag.get("hidden").is_none() {
            tag.set("hidden", Tag::Byte(0));
        }
        merged.push(tag);
    }
    merged.extend(kept_player);
    merged
}

/// Actualiza `servers.dat` en la carpeta del juego de la instancia. Si el
/// archivo del jugador no se puede leer, no se toca.
pub fn sync(game_dir: &Path, official: &[OfficialServer]) -> Result<(), String> {
    let path = game_dir.join(FILE_NAME);
    let managed_path = game_dir.join(MANAGED_FILE);
    let previously_managed: Vec<String> = fs::read(&managed_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let mut root = if path.exists() {
        let size = fs::metadata(&path)
            .map_err(|error| error.to_string())?
            .len();
        if size > MAX_FILE_BYTES {
            return Err("servers.dat es demasiado grande; no se modificó".into());
        }
        parse(&fs::read(&path).map_err(|error| error.to_string())?)?
    } else {
        Tag::Compound(Vec::new())
    };
    let existing = match root.get("servers") {
        Some(Tag::List(_, items)) => items.clone(),
        _ => Vec::new(),
    };
    let merged = merge(existing, official, &previously_managed);
    root.set("servers", Tag::List(10, merged));
    let bytes = serialize(&root);
    if fs::read(&path).ok().as_deref() != Some(bytes.as_slice()) {
        let temporary = game_dir.join("servers.dat.aureus-tmp");
        fs::write(&temporary, &bytes).map_err(|error| error.to_string())?;
        #[cfg(target_os = "windows")]
        if path.exists() {
            fs::remove_file(&path).map_err(|error| error.to_string())?;
        }
        fs::rename(&temporary, &path).map_err(|error| error.to_string())?;
    }
    let addresses: Vec<&str> = official
        .iter()
        .map(|server| server.address.as_str())
        .collect();
    fs::write(
        managed_path,
        serde_json::to_vec(&addresses).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, ip: &str) -> Tag {
        Tag::Compound(vec![
            ("name".into(), Tag::String(name.into())),
            ("ip".into(), Tag::String(ip.into())),
        ])
    }

    fn official(name: &str, address: &str) -> OfficialServer {
        OfficialServer {
            name: name.into(),
            address: address.into(),
        }
    }

    fn names(list: &[Tag]) -> Vec<String> {
        list.iter()
            .map(|tag| match tag.get("name") {
                Some(Tag::String(name)) => name.clone(),
                _ => String::new(),
            })
            .collect()
    }

    #[test]
    fn nbt_round_trips_every_tag_kind() {
        let root = Tag::Compound(vec![
            ("b".into(), Tag::Byte(-3)),
            ("s".into(), Tag::Short(300)),
            ("i".into(), Tag::Int(-70000)),
            ("l".into(), Tag::Long(1 << 40)),
            ("f".into(), Tag::Float(1.5)),
            ("d".into(), Tag::Double(-2.25)),
            ("ba".into(), Tag::ByteArray(vec![1, -1])),
            ("t".into(), Tag::String("ñandú \u{0} 🎮".into())),
            ("li".into(), Tag::List(8, vec![Tag::String("a".into())])),
            ("empty".into(), Tag::List(0, vec![])),
            ("ia".into(), Tag::IntArray(vec![1, -2])),
            ("la".into(), Tag::LongArray(vec![i64::MIN])),
        ]);
        assert_eq!(parse(&serialize(&root)).unwrap(), root);
    }

    #[test]
    fn modified_utf8_matches_java() {
        assert_eq!(encode_modified_utf8("\u{0}"), vec![0xC0, 0x80]);
        assert_eq!(encode_modified_utf8("🎮").len(), 6);
    }

    #[test]
    fn truncated_files_are_rejected() {
        let bytes = serialize(&Tag::Compound(vec![(
            "servers".into(),
            Tag::List(10, vec![entry("a", "b")]),
        )]));
        assert!(parse(&bytes[..bytes.len() - 3]).is_err());
    }

    #[test]
    fn officials_go_first_and_player_servers_stay() {
        let existing = vec![
            entry("Mío", "mio.net"),
            entry("Viejo", "Play.Example.org:25565"),
        ];
        let merged = merge(existing, &[official("Oficial", "play.example.org")], &[]);
        assert_eq!(names(&merged), ["Oficial", "Mío"]);
    }

    #[test]
    fn official_icon_survives_and_old_addresses_are_removed() {
        let mut with_icon = entry("Antes", "nuevo.net");
        with_icon.set("icon", Tag::String("base64".into()));
        let existing = vec![
            entry("Retirado", "viejo.net"),
            with_icon,
            entry("Mío", "mio.net"),
        ];
        let merged = merge(
            existing,
            &[official("Nuevo", "nuevo.net")],
            &["viejo.net".into()],
        );
        assert_eq!(names(&merged), ["Nuevo", "Mío"]);
        assert_eq!(merged[0].get("icon"), Some(&Tag::String("base64".into())));
    }

    #[test]
    fn sync_writes_and_updates_the_file() {
        let dir = std::env::temp_dir().join(format!("aureus-servers-dat-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        sync(&dir, &[official("Uno", "uno.net")]).unwrap();
        sync(&dir, &[official("Dos", "dos.net:25570")]).unwrap();
        let root = parse(&fs::read(dir.join(FILE_NAME)).unwrap()).unwrap();
        let Some(Tag::List(_, servers)) = root.get("servers") else {
            panic!()
        };
        assert_eq!(names(servers), ["Dos"]);
        fs::remove_dir_all(&dir).unwrap();
    }
}
