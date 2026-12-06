use image::imageops::FilterType;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    env,
    error::Error,
    fs::{self, File, OpenOptions},
    io::{self, Cursor, Write},
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};
use zip::{write::FileOptions, CompressionMethod, ZipWriter};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const EXE: &str = "Simple-PSD-Mascot.exe";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const RUNTIME_GUIDES: [&str; 3] = [
    "voice/README.txt",
    "cache/rust-v1/README.txt",
    "logs/README.txt",
];

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match args.iter().map(|s| Path::new(s)).collect::<Vec<_>>().as_slice() {
        [cmd, dir] if cmd.as_os_str() == "audit" => {
            println!("{}", serde_json::to_string_pretty(&audit(dir)?)?);
        }
        [cmd, exe, output] if cmd.as_os_str() == "package" => package(exe, output)?,
        [cmd, png, ico] if cmd.as_os_str() == "icon" => icon(png, ico)?,
        [cmd, exe, psd, output] if cmd.as_os_str() == "benchmark" => {
            let start = Instant::now();
            let status = Command::new(exe).arg("--render").arg(psd).arg(output).status()?;
            if !status.success() { return Err(format!("renderer exited with {status}").into()); }
            println!("{} ms", start.elapsed().as_millis());
        }
        [cmd] if cmd.as_os_str() == "check" => {
            let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
            let status = Command::new(cargo).args(["check", "--locked", "--all-targets", "--features", "release-tools"]).status()?;
            if !status.success() { return Err(format!("build check exited with {status}").into()); }
        }
        _ => return Err("Usage: release-tools audit <distribution> | package <exe> <output> | icon <png> <ico> | benchmark <exe> <psd> <png> | check".into()),
    }
    Ok(())
}

fn entries(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            files.extend(entries(&entry.path())?);
        } else if kind.is_file() {
            files.push(entry.path());
        }
    }
    files.sort();
    Ok(files)
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn audit(root: &Path) -> Result<Value> {
    let exe = fs::read(root.join(EXE))?;
    check_pe(&exe)?;
    for guide in RUNTIME_GUIDES {
        if !root.join(guide).is_file() {
            return Err(format!("Missing runtime folder guide: {guide}").into());
        }
    }
    let mut files = Vec::new();
    for entry in entries(root)? {
        let relative = entry
            .strip_prefix(root)?
            .to_string_lossy()
            .replace('\\', "/");
        let lower = relative.to_ascii_lowercase();
        let extension = Path::new(&lower)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        if [
            "py", "pyd", "dll", "psd", "wav", "mp3", "ogg", "jpeg", "jpg",
        ]
        .contains(&extension)
            || (extension == "png" && lower != "app-icon.png")
        {
            return Err(format!("Unexpected distribution file: {relative}").into());
        }
        let bytes = fs::read(entry)?;
        files.push(json!({"path": relative, "sha256": digest(&bytes), "size": bytes.len()}));
    }
    Ok(json!({"files": files}))
}

fn check_pe(bytes: &[u8]) -> Result<()> {
    let offset = bytes
        .get(60..64)
        .map(|offset| u32::from_le_bytes(offset.try_into().unwrap()) as usize);
    if bytes.starts_with(b"MZ")
        && offset.is_some_and(|offset| {
            bytes.get(offset..offset.saturating_add(6)) == Some(b"PE\0\0\x64\x86")
        })
    {
        Ok(())
    } else {
        Err("Expected a Windows x64 executable".into())
    }
}

fn package(exe: &Path, output: &Path) -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let binary = fs::read(exe)?;
    check_pe(&binary)?;
    fs::create_dir_all(output)?;
    let archive = output.join(format!("Simple-PSD-Mascot-v{VERSION}-windows-x64.zip"));
    let source = output.join(format!("Simple-PSD-Mascot-v{VERSION}-source.zip"));
    if archive.exists() || source.exists() {
        return Err("Output archives already exist".into());
    }
    archive_files(&archive, |zip| {
        add(zip, EXE, &binary)?;
        for name in [
            "README.md",
            "CHANGELOG.md",
            "LICENSE",
            "ICON-LICENSE.md",
            "THIRD_PARTY_NOTICES.md",
        ] {
            add(zip, name, &fs::read(root.join(name))?)?;
        }
        for guide in RUNTIME_GUIDES {
            add(
                zip,
                guide,
                &fs::read(root.join("distribution").join(guide))?,
            )?;
        }
        let distribution = root.join("distribution");
        for file in entries(&distribution.join("licenses"))? {
            let name = file
                .strip_prefix(&distribution)?
                .to_string_lossy()
                .replace('\\', "/");
            add(zip, &name, &fs::read(file)?)?;
        }
        Ok(())
    })?;
    archive_files(&source, |zip| {
        for name in [
            "Cargo.toml",
            "Cargo.lock",
            "build.rs",
            ".gitignore",
            "README.md",
            "CHANGELOG.md",
            "LICENSE",
            "ICON-LICENSE.md",
            "THIRD_PARTY_NOTICES.md",
            "app-icon.png",
            "app-icon.ico",
        ] {
            add(zip, name, &fs::read(root.join(name))?)?;
        }
        for dir in ["src", "vendor", "tests", "distribution"] {
            if !root.join(dir).exists() {
                continue;
            }
            for file in entries(&root.join(dir))? {
                add(
                    zip,
                    &file
                        .strip_prefix(root)?
                        .to_string_lossy()
                        .replace('\\', "/"),
                    &fs::read(file)?,
                )?;
            }
        }
        Ok(())
    })?;
    println!("{}  {}", digest(&fs::read(&archive)?), archive.display());
    println!("{}  {}", digest(&fs::read(&source)?), source.display());
    Ok(())
}

fn archive_files(
    path: &Path,
    writer: impl FnOnce(&mut ZipWriter<File>) -> Result<()>,
) -> Result<()> {
    let mut zip = ZipWriter::new(OpenOptions::new().write(true).create_new(true).open(path)?);
    let result = writer(&mut zip).and_then(|_| {
        zip.finish()?;
        Ok(())
    });
    drop(zip);
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

fn add(zip: &mut ZipWriter<File>, name: &str, bytes: &[u8]) -> Result<()> {
    zip.start_file(
        name,
        FileOptions::default().compression_method(CompressionMethod::Deflated),
    )?;
    zip.write_all(bytes)?;
    Ok(())
}

fn icon(input: &Path, output: &Path) -> Result<()> {
    let image = image::open(input)?.into_rgba8();
    if image.width() != image.height() {
        return Err("Icon input must be square".into());
    }
    let sizes = [256u16, 128, 64, 48, 32, 16];
    let mut ico = Vec::from([0, 0, 1, 0]);
    ico.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut payloads = Vec::new();
    let mut offset = (6 + sizes.len() * 16) as u32;
    for size in sizes {
        let small = image::imageops::resize(&image, size.into(), size.into(), FilterType::Lanczos3);
        let mut data = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(small).write_to(&mut data, image::ImageFormat::Png)?;
        let data = data.into_inner();
        ico.extend_from_slice(&[size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend_from_slice(&(data.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
        payloads.push(data);
    }
    for data in payloads {
        ico.extend(data);
    }
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)?
        .write_all(&ico)?;
    println!(
        "{}",
        serde_json::to_string_pretty(
            &json!({"png": digest(&fs::read(input)?), "ico": digest(&ico)})
        )?
    );
    Ok(())
}
