#![cfg(windows)]

use std::{os::windows::ffi::OsStrExt, path::Path, ptr::null_mut, slice};
use windows_sys::Win32::{
    Foundation::{FreeLibrary, HMODULE},
    System::LibraryLoader::{
        FindResourceW, LoadLibraryExW, LoadResource, LockResource, SizeofResource,
        LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE,
    },
};

struct Image(HMODULE);

impl Drop for Image {
    fn drop(&mut self) {
        unsafe {
            FreeLibrary(self.0);
        }
    }
}

impl Image {
    fn resource(&self, kind: u16, id: u16) -> &[u8] {
        unsafe {
            let found = FindResourceW(self.0, usize::from(id) as _, usize::from(kind) as _);
            assert!(!found.is_null(), "resource type {kind}, id {id} is missing");
            let loaded = LoadResource(self.0, found);
            assert!(!loaded.is_null());
            let data = LockResource(loaded);
            assert!(!data.is_null());
            slice::from_raw_parts(data.cast(), SizeofResource(self.0, found) as usize)
        }
    }
}

#[test]
fn executable_contains_every_size_of_the_application_icon() {
    let file = Path::new(env!("CARGO_BIN_EXE_simple-psd-mascot"));
    let filename: Vec<u16> = file.as_os_str().encode_wide().chain(Some(0)).collect();
    let image = Image(unsafe {
        LoadLibraryExW(
            filename.as_ptr(),
            null_mut(),
            LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE,
        )
    });
    assert!(!image.0.is_null());
    let original = include_bytes!("../app-icon.ico");
    let count = u16::from_le_bytes(original[4..6].try_into().unwrap()) as usize;
    let group = image.resource(14, 1);
    assert_eq!(&group[..6], &original[..6]);
    assert_eq!(group.len(), 6 + count * 14);
    for (i, entry) in group[6..].chunks_exact(14).enumerate() {
        let ico = &original[6 + i * 16..6 + (i + 1) * 16];
        assert_eq!(&entry[..12], &ico[..12]);
        let id = u16::from_le_bytes(entry[12..14].try_into().unwrap());
        let size = u32::from_le_bytes(ico[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(ico[12..16].try_into().unwrap()) as usize;
        assert_eq!(image.resource(3, id), &original[offset..offset + size]);
    }
}
