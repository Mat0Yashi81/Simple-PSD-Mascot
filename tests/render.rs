use std::{
    fs,
    io::BufReader,
    path::PathBuf,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

fn u16_be(bytes: &mut Vec<u8>, value: u16) {
    bytes.extend(value.to_be_bytes());
}
fn u32_be(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend(value.to_be_bytes());
}

fn layer_record(name: [u8; 3], hidden: bool) -> Vec<u8> {
    let mut result = vec![];
    for coordinate in [0, 0, 1, 1] {
        u32_be(&mut result, coordinate);
    }
    u16_be(&mut result, 4);
    for id in [0, 1, 2, u16::MAX] {
        u16_be(&mut result, id);
        u32_be(&mut result, 3);
    }
    result.extend(b"8BIMnorm");
    result.extend([255, 0, if hidden { 2 } else { 0 }, 0]);
    u32_be(&mut result, 12);
    u32_be(&mut result, 0);
    u32_be(&mut result, 0);
    result.push(3);
    result.extend(name);
    result
}

fn fixture() -> Vec<u8> {
    let mut psd = Vec::from(*b"8BPS\0\x01\0\0\0\0\0\0");
    u16_be(&mut psd, 3);
    u32_be(&mut psd, 1);
    u32_be(&mut psd, 1);
    u16_be(&mut psd, 8);
    u16_be(&mut psd, 3);
    u32_be(&mut psd, 0);
    u32_be(&mut psd, 0);
    let mut layer_info = Vec::new();
    u16_be(&mut layer_info, 2);
    layer_info.extend(layer_record(*b"red", false));
    layer_info.extend(layer_record(*b"blu", true));
    for value in [255u8, 0, 0, 255, 0, 0, 255, 255] {
        u16_be(&mut layer_info, 0);
        layer_info.push(value);
    }
    u32_be(&mut psd, layer_info.len() as u32 + 8);
    u32_be(&mut psd, layer_info.len() as u32);
    psd.extend(layer_info);
    u32_be(&mut psd, 0);
    u16_be(&mut psd, 0);
    psd.extend([255, 0, 0]);
    psd
}

struct Temporary(PathBuf);

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn render_honors_layer_order_and_visibility() {
    let suffix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let destination = Temporary(std::env::temp_dir().join(format!("psd-mascot-test-{suffix}")));
    fs::create_dir(&destination.0).unwrap();
    let input = destination.0.join("layers.psd");
    let output = destination.0.join("render.png");
    let flags = destination.0.join("visibility.json");
    fs::write(&input, fixture()).unwrap();
    let run = |override_visibility: bool| {
        let mut launch = Command::new(env!("CARGO_BIN_EXE_simple-psd-mascot"));
        launch.arg("--render").arg(&input).arg(&output);
        if override_visibility {
            launch.arg(&flags);
        }
        assert!(launch.status().unwrap().success());
        let mut reader = png::Decoder::new(BufReader::new(fs::File::open(&output).unwrap()))
            .read_info()
            .unwrap();
        let mut data = [0; 4];
        reader.next_frame(&mut data).unwrap();
        data
    };
    assert_eq!(run(false), [255, 0, 0, 255]);
    fs::write(&flags, r#"{"1":true}"#).unwrap();
    assert_eq!(run(true), [0, 0, 255, 255]);
}
