use crate::model::*;
use base64::{engine::general_purpose::URL_SAFE, Engine};
use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};
type Res<T> = Result<T, String>;
pub fn err(e: impl ToString) -> String {
    e.to_string()
}
/// Data folder. Portable by default: NovaData next to the EXE. When that folder cannot be
/// written (for example under Program Files) the per-user folder is used instead:
/// %LOCALAPPDATA%\NovaRust\NovaData on Windows.
pub fn home() -> PathBuf {
    let portable = std::env::current_exe()
        .unwrap_or_default()
        .parent()
        .unwrap_or(Path::new("."))
        .join("NovaData");
    if writable(&portable) {
        return portable;
    }
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .map(|base| base.join("NovaRust").join("NovaData"))
        .unwrap_or(portable)
}
pub fn writable(dir: &Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".write-test-{}", std::process::id()));
    let ok = fs::write(&probe, b"").is_ok();
    let _ = fs::remove_file(&probe);
    ok
}
fn limit(r: impl Read) -> Res<Vec<u8>> {
    let mut b = Vec::new();
    r.take(16777217).read_to_end(&mut b).map_err(err)?;
    if b.len() > 16777216 {
        return Err("Файл больше 16 МБ".into());
    }
    Ok(b)
}
pub fn json(p: &Profile) -> Res<Vec<u8>> {
    serde_json::to_vec_pretty(p).map_err(err)
}
pub fn code(p: &Profile) -> Res<String> {
    let mut z = ZlibEncoder::new(vec![], Compression::best());
    z.write_all(&serde_json::to_vec(p).map_err(err)?)
        .map_err(err)?;
    Ok(format!("NB1:{}", URL_SAFE.encode(z.finish().map_err(err)?)))
}
pub fn parse(b: &[u8]) -> Res<Profile> {
    let b = b.strip_prefix(&[239, 187, 191]).unwrap_or(b);
    if let Some(s) = b.strip_prefix(b"NB1:") {
        let raw = URL_SAFE
            .decode(
                s.iter()
                    .copied()
                    .filter(|x| !x.is_ascii_whitespace())
                    .collect::<Vec<_>>(),
            )
            .map_err(err)?;
        return parse_json(&limit(ZlibDecoder::new(raw.as_slice()))?);
    }
    parse_json(b)
}
fn parse_json(b: &[u8]) -> Res<Profile> {
    let v: serde_json::Value = serde_json::from_slice(b).map_err(err)?;
    if !v["buttons"].is_array() {
        return Err("Нет массива buttons".into());
    }
    let mut p: Profile = serde_json::from_value(v).map_err(err)?;
    p.clean()?;
    Ok(p)
}
fn stamp() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S-%3f").to_string()
}
pub fn export(dir: &Path, p: &Profile) -> Res<String> {
    let file = dir.join(format!("profile-{}.nbp", stamp()));
    fs::create_dir_all(dir).map_err(err)?;
    fs::write(&file, json(p)?).map_err(err)?;
    Ok(file.display().to_string())
}
pub fn save(dir: &Path, data: &Data) -> Res<()> {
    fs::create_dir_all(dir).map_err(err)?;
    let b = serde_json::to_vec_pretty(data).map_err(err)?;
    if b.len() > 16 * 1024 * 1024 {
        return Err("Состояние превышает 16 МБ. Сократи заметки.".into());
    }
    let tmp = dir.join("pending.json");
    let file = dir.join("state.json");
    let prev = dir.join("previous.json");
    {
        let mut f = fs::File::create(&tmp).map_err(err)?;
        f.write_all(&b).map_err(err)?;
        f.sync_all().map_err(err)?;
    }
    if file.exists() && read_data(&file).is_ok() {
        fs::copy(&file, prev).map_err(err)?;
    }
    fs::rename(tmp, file).map_err(err)
}
fn decode_data(b: &[u8]) -> Res<Data> {
    let v: serde_json::Value = serde_json::from_slice(b).map_err(err)?;
    if !v["profiles"].is_array() {
        return Err("В копии нет профилей".into());
    }
    let mut d: Data = serde_json::from_value(v).map_err(err)?;
    d.validate()?;
    Ok(d)
}
fn read_data(f: &Path) -> Res<Data> {
    decode_data(&limit(fs::File::open(f).map_err(err)?)?)
}
pub fn load(dir: &Path) -> Res<Data> {
    let file = dir.join("state.json");
    let prev = dir.join("previous.json");
    if !file.exists() && !prev.exists() {
        return Ok(Data::default());
    }
    read_data(&file).or_else(|_| {
        let mut d = read_data(&prev)?;
        d.record("Восстановлено из previous.json");
        Ok(d)
    })
}
pub fn backup(dir: &Path, d: &Data) -> Res<PathBuf> {
    fs::create_dir_all(dir).map_err(err)?;
    let path = dir.join(format!("backup-{}.zip", stamp()));
    let mut z = zip::ZipWriter::new(fs::File::create_new(&path).map_err(err)?);
    let opts = zip::write::SimpleFileOptions::default();
    z.start_file("nova-rust.json", opts).map_err(err)?;
    z.write_all(&serde_json::to_vec(d).map_err(err)?)
        .map_err(err)?;
    for (i, p) in d.profiles.iter().enumerate() {
        z.start_file(format!("profiles/profile_{i}.nbp"), opts)
            .map_err(err)?;
        z.write_all(&json(p)?).map_err(err)?;
    }
    z.finish().map_err(err)?;
    Ok(path)
}
pub enum Import {
    Pack(Profile),
    Whole(Box<Data>),
    Profiles(Vec<Profile>),
    Text(Note),
}
pub fn import(path: &Path) -> Res<Import> {
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let f = fs::File::open(path).map_err(err)?;
    if ext == "nbbackup" || ext == "zip" {
        let mut z = zip::ZipArchive::new(f).map_err(err)?;
        if z.len() > 512 {
            return Err("Слишком много файлов".into());
        }
        if let Ok(item) = z.by_name("nova-rust.json") {
            return Ok(Import::Whole(Box::new(decode_data(&limit(item)?)?)));
        }
        let mut pp = Vec::new();
        let mut size = 0;
        for i in 0..z.len() {
            let item = z.by_index(i).map_err(err)?;
            if item.name().starts_with("profiles/") && !item.is_dir() {
                let bytes = limit(item)?;
                size += bytes.len();
                if size > 16777216 {
                    return Err("Слишком много данных".into());
                }
                pp.push(parse(&bytes)?)
            }
        }
        if pp.is_empty() {
            return Err("Нет профилей в архиве".into());
        }
        return Ok(Import::Profiles(pp));
    }
    let b = limit(f)?;
    if ext == "nrp" {
        return crate::extensions::pack(&b).map(Import::Pack);
    }
    if matches!(ext.as_str(), "txt" | "md" | "html" | "htm") {
        let body = String::from_utf8(b).map_err(err)?;
        #[cfg(windows)]
        let body = if ext.starts_with("ht") {
            article(&body)
        } else {
            body
        };
        Ok(Import::Text(Note {
            title: path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            body,
            ..Default::default()
        }))
    } else {
        Ok(Import::Profiles(vec![parse(&b)?]))
    }
}
#[cfg(windows)]
fn article(s: &str) -> String {
    let doc = scraper::Html::parse_document(s);
    for q in [".bbWrapper", "article", "main", "body"] {
        let sel = scraper::Selector::parse(q).unwrap();
        let t = doc
            .select(&sel)
            .map(|el| {
                el.text()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        if !t.is_empty() {
            return t.chars().take(350000).collect();
        }
    }
    String::new()
}
#[cfg(windows)]
pub fn web(s: &str) -> Res<String> {
    if !s.starts_with("https://") {
        return Err("Нужна ссылка HTTPS".into());
    }
    let r = ureq::get(s)
        .timeout(std::time::Duration::from_secs(18))
        .call()
        .map_err(err)?;
    let raw = limit(r.into_reader())?;
    let t = article(&String::from_utf8_lossy(&raw));
    if t.len() < 20 {
        return Err("Страница недоступна".into());
    }
    Ok(t)
}
