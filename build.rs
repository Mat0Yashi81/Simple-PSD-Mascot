use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=app-icon.ico");
    println!("cargo:rerun-if-env-changed=WINDRES");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    let resource = out.join("app-icon.res");
    fs::write(&resource, icon_resources(include_bytes!("app-icon.ico")))
        .expect("write Windows icon resource");

    let link_input = if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        let object = out.join("app-icon.o");
        let target = env::var("TARGET").expect("Cargo TARGET");
        let arch = target
            .split('-')
            .next()
            .expect("Windows target architecture");
        let prefixed = format!("{arch}-w64-mingw32-windres");
        let windres = env::var_os("WINDRES");
        let mut names = vec![prefixed.into(), "windres".into()];
        if let Some(name) = windres {
            names = vec![name];
        }
        let status = names
            .into_iter()
            .find_map(|name| {
                match Command::new(name)
                    .args(["-J", "res", "-O", "coff", "-i"])
                    .arg(&resource)
                    .arg("-o")
                    .arg(&object)
                    .status()
                {
                    Ok(status) => Some(status),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                    Err(error) => panic!("run windres: {error}"),
                }
            })
            .expect("GNU Windows builds need MinGW windres on PATH or in WINDRES");
        assert!(
            status.success(),
            "windres could not convert the icon resource"
        );
        object
    } else {
        resource
    };

    println!(
        "cargo:rustc-link-arg-bin=simple-psd-mascot={}",
        link_input.display()
    );
}

/// Converts an ICO directory to one RT_GROUP_ICON plus its individual RT_ICON resources.
fn icon_resources(ico: &[u8]) -> Vec<u8> {
    assert_eq!(&ico[..4], &[0, 0, 1, 0], "expected a Windows ICO");
    let count = u16::from_le_bytes(ico[4..6].try_into().unwrap());
    assert!(count > 0, "the icon must contain at least one size");
    let mut resources = Vec::new();
    let mut group = ico[..6].to_vec();

    // A .res stream starts with an empty resource header.
    resource_entry(&mut resources, 0, 0, &[]);
    for (index, directory) in ico[6..6 + usize::from(count) * 16]
        .chunks_exact(16)
        .enumerate()
    {
        let id = u16::try_from(index + 1).unwrap();
        let length = u32::from_le_bytes(directory[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(directory[12..16].try_into().unwrap()) as usize;
        resource_entry(&mut resources, 3, id, &ico[offset..offset + length]);
        // The group entry uses a resource ID instead of the ICO file offset.
        group.extend_from_slice(&directory[..12]);
        group.extend_from_slice(&id.to_le_bytes());
    }
    resource_entry(&mut resources, 14, 1, &group);
    resources
}

fn resource_entry(output: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    output.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
    output.extend_from_slice(&32u32.to_le_bytes());
    for ordinal in [kind, id] {
        output.extend_from_slice(&0xffffu16.to_le_bytes());
        output.extend_from_slice(&ordinal.to_le_bytes());
    }
    // Data version, memory flags, language, version, and characteristics.
    output.extend_from_slice(&[0; 16]);
    output.extend_from_slice(data);
    output.resize(output.len().next_multiple_of(4), 0);
}
