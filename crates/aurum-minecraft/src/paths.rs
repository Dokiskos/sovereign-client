use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct McPaths {
    pub root: PathBuf,
}

impl McPaths {
    pub fn instance(&self, id: &str) -> PathBuf {
        self.root.join("instances").join(id)
    }

    pub fn cache(&self) -> PathBuf {
        self.root.join("cache")
    }

    pub fn profiles_file(&self) -> PathBuf {
        self.root.join("profiles.json")
    }
}
