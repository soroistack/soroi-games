#[cfg(not(target_arch = "wasm32"))]
pub use std::fs::*;

#[cfg(target_arch = "wasm32")]
pub use browser::*;

#[cfg(target_arch = "wasm32")]
mod browser {
    use std::io::{Error, ErrorKind, Result};
    use std::path::{Path, PathBuf};

    use wasm_bindgen::JsCast;

    fn storage() -> Result<web_sys::Storage> {
        let found = js_sys::Reflect::get(&js_sys::global(), &"localStorage".into()).ok().filter(|s| s.is_object());
        found.map(JsCast::unchecked_into).ok_or(Error::from(ErrorKind::Unsupported))
    }

    fn key(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    pub fn read_to_string(path: impl AsRef<Path>) -> Result<String> {
        storage()?.get_item(&key(path.as_ref())).ok().flatten().ok_or(Error::from(ErrorKind::NotFound))
    }

    pub fn read(path: impl AsRef<Path>) -> Result<Vec<u8>> {
        read_to_string(path).map(String::into_bytes)
    }

    pub fn write(path: impl AsRef<Path>, text: impl AsRef<[u8]>) -> Result<()> {
        let text = String::from_utf8_lossy(text.as_ref());
        storage()?.set_item(&key(path.as_ref()), &text).map_err(|_| Error::from(ErrorKind::StorageFull))
    }

    pub fn remove_file(path: impl AsRef<Path>) -> Result<()> {
        storage()?.remove_item(&key(path.as_ref())).map_err(|_| Error::from(ErrorKind::NotFound))
    }

    pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> Result<()> {
        write(to, read_to_string(&from)?)?;
        remove_file(from)
    }

    pub fn create_dir_all(_: impl AsRef<Path>) -> Result<()> {
        Ok(())
    }

    pub struct Entry(PathBuf);

    impl Entry {
        pub fn path(&self) -> PathBuf {
            self.0.clone()
        }
    }

    pub fn read_dir(folder: impl AsRef<Path>) -> Result<impl Iterator<Item = Result<Entry>>> {
        let (storage, folder) = (storage()?, folder.as_ref().to_path_buf());
        let keys: Vec<String> = (0..storage.length().unwrap_or(0)).filter_map(|i| storage.key(i).ok()?).collect();
        Ok(keys.into_iter().map(PathBuf::from).filter(move |path| path.parent() == Some(&folder)).map(|path| Ok(Entry(path))))
    }
}
