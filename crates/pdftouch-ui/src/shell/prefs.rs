//! What the shell remembers between runs: the last folder, the recent files, the filter and
//! the style of the text added last. Each is kept in the [`Store`] the moment it changes.

use std::path::{Path, PathBuf};

use pdftouch_core::editor::Rgb;
use pdftouch_core::kinds::Kind;
use pdftouch_settings::Setting;

use super::{Shell, TextStyle, normal};
use crate::shell::FaceId;
use crate::store::Store;

/// How many files the recent list keeps.
pub const MAX_RECENT: usize = 10;

impl Shell {
    /// A shell that keeps its settings in this store, starting from what is in it.
    pub fn with_store(store: Store) -> Self {
        let mut shell = Self::new();
        shell.hidden = store
            .list(Setting::HiddenKinds)
            .iter()
            .filter_map(|name| Kind::parse(name))
            .collect();
        shell.tools.style = style_of(&store.list(Setting::AddText));
        shell.store = store;
        shell
    }

    /// The settings.
    pub fn store(&self) -> &Store {
        &self.store
    }

    /// The settings, to be changed.
    pub fn store_mut(&mut self) -> &mut Store {
        &mut self.store
    }

    /// Write the filter down.
    pub(super) fn keep_filter(&mut self) {
        let names = self.hidden.iter().map(|kind| kind.name().to_owned());
        let mut names: Vec<String> = names.collect();
        names.sort();
        self.store.put_list(Setting::HiddenKinds, names);
    }

    /// Write the style of the text added last down.
    pub(super) fn keep_text_style(&mut self) {
        let style = &self.tools.style;
        let (path, index) = style.face.as_ref().map_or_else(
            || (String::new(), 0),
            |face| (face.path.display().to_string(), face.index),
        );
        let list = vec![
            path,
            index.to_string(),
            style.size.to_string(),
            style.color.r.to_string(),
            style.color.g.to_string(),
            style.color.b.to_string(),
        ];
        self.store.put_list(Setting::AddText, list);
    }

    /// The folder file windows start in: where the last file came from or went to.
    pub fn last_dir(&self) -> Option<PathBuf> {
        let dir = PathBuf::from(self.store.text(Setting::LastDir)?);
        dir.is_dir().then_some(dir)
    }

    /// Remember a file the person opened or saved: its folder, and a place at the top of the
    /// recent list.
    pub(super) fn remember(&mut self, path: &Path) {
        if let Some(folder) = path
            .parent()
            .filter(|folder| !folder.as_os_str().is_empty())
        {
            self.store
                .put_text(Setting::LastDir, &folder.display().to_string());
        }
        let wanted = normal(path);
        let mut recent: Vec<String> = self
            .store
            .list(Setting::Recent)
            .into_iter()
            .filter(|old| normal(Path::new(old)) != wanted)
            .collect();
        recent.insert(0, path.display().to_string());
        recent.truncate(MAX_RECENT);
        self.store.put_list(Setting::Recent, recent);
    }

    /// The recent files that are still there, newest first.
    pub fn recent(&self) -> Vec<PathBuf> {
        self.store
            .list(Setting::Recent)
            .into_iter()
            .map(PathBuf::from)
            .filter(|path| path.exists())
            .collect()
    }

    /// Forget the recent files.
    pub fn clear_recent(&mut self) {
        self.store.put_list(Setting::Recent, Vec::new());
    }
}

/// The style a stored list says (path, face index, size, red, green, blue); anything that
/// does not read as that is the default style.
fn style_of(list: &[String]) -> TextStyle {
    let [path, index, size, r, g, b] = list else {
        return TextStyle::default();
    };
    let number = |text: &String| text.parse::<f64>().ok().filter(|value| value.is_finite());
    let (Some(size), Some(r), Some(g), Some(b), Ok(index)) =
        (number(size), number(r), number(g), number(b), index.parse())
    else {
        return TextStyle::default();
    };
    let face = (!path.is_empty()).then(|| FaceId {
        path: PathBuf::from(path),
        index,
    });
    TextStyle {
        face,
        size: size.clamp(super::TEXT_SIZES.0, super::TEXT_SIZES.1),
        color: Rgb::new(r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0)),
    }
}
