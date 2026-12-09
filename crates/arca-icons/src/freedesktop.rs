use super::Icon;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const MOST_TEXT: u64 = 4 << 20;
const MOST_PICTURE: u64 = 1 << 20;
const LAST_RESORT: [&str; 3] = ["application-x-generic", "text-x-generic", "unknown"];

pub(crate) struct Desktop {
    globs: HashMap<String, (u32, String)>,
    specific: HashMap<String, String>,
    generic: HashMap<String, String>,
    themes: Vec<Theme>,
    pixmaps: Vec<PathBuf>,
}

struct Theme {
    roots: Vec<PathBuf>,
    dirs: Vec<Dir>,
}

struct Dir {
    path: String,
    size: u32,
    min: u32,
    max: u32,
    threshold: u32,
    kind: DirKind,
}

#[derive(Clone, Copy, PartialEq)]
enum DirKind {
    Fixed,
    Scalable,
    Threshold,
}

fn read_text(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MOST_TEXT {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

impl Desktop {
    pub(crate) fn new(data_dirs: &[PathBuf], icon_dirs: &[PathBuf], wanted: &[String]) -> Desktop {
        let mut globs: HashMap<String, (u32, String)> = HashMap::new();
        let mut specific = HashMap::new();
        let mut generic = HashMap::new();
        for dir in data_dirs.iter().rev() {
            let mime = dir.join("mime");
            if let Some(text) = read_text(&mime.join("globs2")) {
                for (weight, kind, ext) in parse_globs(&text) {
                    let better = globs.get(&ext).is_none_or(|(had, _)| weight >= *had);
                    if better {
                        globs.insert(ext, (weight, kind));
                    }
                }
            }
            if let Some(text) = read_text(&mime.join("icons")) {
                specific.extend(parse_pairs(&text));
            }
            if let Some(text) = read_text(&mime.join("generic-icons")) {
                generic.extend(parse_pairs(&text));
            }
        }
        let mut themes = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        let mut queue: Vec<String> = wanted.to_vec();
        while let Some(name) = (!queue.is_empty()).then(|| queue.remove(0)) {
            if seen.contains(&name) || name.is_empty() || name.contains(['/', '\\']) {
                continue;
            }
            seen.push(name.clone());
            let roots: Vec<PathBuf> = icon_dirs
                .iter()
                .map(|base| base.join(&name))
                .filter(|root| root.is_dir())
                .collect();
            let Some(index) = roots
                .iter()
                .find_map(|root| read_text(&root.join("index.theme")))
            else {
                continue;
            };
            let (dirs, inherits) = parse_index(&index);
            queue.splice(0..0, inherits);
            if name != "hicolor" {
                themes.push(Theme { roots, dirs });
            }
        }
        let hicolor: Vec<PathBuf> = icon_dirs
            .iter()
            .map(|base| base.join("hicolor"))
            .filter(|root| root.is_dir())
            .collect();
        if let Some(index) = hicolor
            .iter()
            .find_map(|root| read_text(&root.join("index.theme")))
        {
            themes.push(Theme {
                roots: hicolor,
                dirs: parse_index(&index).0,
            });
        }
        let pixmaps = data_dirs.iter().map(|dir| dir.join("pixmaps")).collect();
        Desktop {
            globs,
            specific,
            generic,
            themes,
            pixmaps,
        }
    }

    pub(crate) fn names(&self, name: &str, is_dir: bool) -> Vec<String> {
        if is_dir {
            return vec!["folder".into()];
        }
        let leaf = name.rsplit(['/', '\\']).next().unwrap_or(name);
        let mime = leaf
            .rsplit_once('.')
            .filter(|(_, ext)| !ext.is_empty())
            .and_then(|(_, ext)| {
                self.globs
                    .get(ext)
                    .or_else(|| self.globs.get(&ext.to_lowercase()))
            })
            .map(|(_, kind)| kind.clone());
        let mut names = Vec::new();
        if let Some(mime) = mime {
            if let Some(icon) = self.specific.get(&mime) {
                names.push(icon.clone());
            }
            names.push(mime.replace('/', "-"));
            if let Some(icon) = self.generic.get(&mime) {
                names.push(icon.clone());
            }
            if let Some((media, _)) = mime.split_once('/') {
                names.push(format!("{media}-x-generic"));
            }
        }
        let mut unique = Vec::new();
        for name in names {
            if !unique.contains(&name) {
                unique.push(name);
            }
        }
        unique
    }

    pub(crate) fn find(&self, names: &[String], px: u32) -> Option<PathBuf> {
        for theme in &self.themes {
            for name in names {
                if let Some(found) = theme.find(name, px) {
                    return Some(found);
                }
            }
        }
        names.iter().find_map(|name| {
            self.pixmaps.iter().find_map(|dir| {
                ["png", "svg"]
                    .iter()
                    .map(|ext| dir.join(format!("{name}.{ext}")))
                    .find(|path| path.is_file())
            })
        })
    }

    pub(crate) fn lookup(&self, name: &str, is_dir: bool, px: u32) -> Option<Icon> {
        let last_resort = LAST_RESORT.map(String::from);
        let path = self
            .find(&self.names(name, is_dir), px)
            .or_else(|| (!is_dir).then(|| self.find(&last_resort, px)).flatten())?;
        load(&path, px)
    }
}

impl Theme {
    fn find(&self, name: &str, px: u32) -> Option<PathBuf> {
        let mut best: Option<(u32, PathBuf)> = None;
        for dir in &self.dirs {
            for root in &self.roots {
                for ext in ["png", "svg"] {
                    let path = root.join(&dir.path).join(format!("{name}.{ext}"));
                    if !path.is_file() {
                        continue;
                    }
                    let distance = dir.distance(px);
                    if distance == 0 {
                        return Some(path);
                    }
                    if best.as_ref().is_none_or(|(had, _)| distance < *had) {
                        best = Some((distance, path));
                    }
                }
            }
        }
        best.map(|(_, path)| path)
    }
}

impl Dir {
    fn distance(&self, px: u32) -> u32 {
        match self.kind {
            DirKind::Fixed => self.size.abs_diff(px),
            DirKind::Scalable => {
                if px < self.min {
                    self.min - px
                } else {
                    px.saturating_sub(self.max)
                }
            }
            DirKind::Threshold => {
                let low = self.size.saturating_sub(self.threshold);
                let high = self.size.saturating_add(self.threshold);
                if px < low {
                    low - px
                } else {
                    px.saturating_sub(high)
                }
            }
        }
    }
}

fn parse_globs(text: &str) -> Vec<(u32, String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') {
            continue;
        }
        let mut parts = line.split(':');
        let (Some(weight), Some(kind), Some(glob)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let flags = parts.next().unwrap_or("");
        let Ok(weight) = weight.trim().parse::<u32>() else {
            continue;
        };
        let Some(ext) = glob.strip_prefix("*.") else {
            continue;
        };
        if ext.is_empty() || ext.contains(['*', '?', '[', '.']) || !kind.contains('/') {
            continue;
        }
        let ext = if flags.split(',').any(|flag| flag == "cs") {
            ext.to_string()
        } else {
            ext.to_lowercase()
        };
        out.push((weight, kind.to_string(), ext));
    }
    out
}

fn parse_pairs(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once(':'))
        .filter(|(mime, icon)| !mime.is_empty() && !icon.is_empty() && !icon.contains(['/', '\\']))
        .map(|(mime, icon)| (mime.to_string(), icon.trim().to_string()))
        .collect()
}

fn parse_index(text: &str) -> (Vec<Dir>, Vec<String>) {
    let mut sections: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut current = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = name.to_string();
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            sections
                .entry(current.clone())
                .or_default()
                .insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    let list = |text: Option<&String>| -> Vec<String> {
        text.map(|text| {
            text.split(',')
                .map(|item| item.trim().to_string())
                .filter(|item| !item.is_empty())
                .collect()
        })
        .unwrap_or_default()
    };
    let head = sections.get("Icon Theme");
    let inherits = list(head.and_then(|head| head.get("Inherits")));
    let mut dirs = Vec::new();
    for path in list(head.and_then(|head| head.get("Directories"))) {
        if path.contains("..") || path.starts_with('/') {
            continue;
        }
        let Some(entry) = sections.get(&path) else {
            continue;
        };
        let number = |key: &str| entry.get(key).and_then(|value| value.parse::<u32>().ok());
        let Some(size) = number("Size") else {
            continue;
        };
        if number("Scale").unwrap_or(1) != 1 || path.contains("symbolic") {
            continue;
        }
        let kind = match entry.get("Type").map(String::as_str) {
            Some("Fixed") => DirKind::Fixed,
            Some("Scalable") => DirKind::Scalable,
            _ => DirKind::Threshold,
        };
        dirs.push(Dir {
            path,
            size,
            min: number("MinSize").unwrap_or(size),
            max: number("MaxSize").unwrap_or(size),
            threshold: number("Threshold").unwrap_or(2),
            kind,
        });
    }
    (dirs, inherits)
}

fn load(path: &Path, px: u32) -> Option<Icon> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MOST_PICTURE || px == 0 || px > 256 {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    match path.extension().and_then(|ext| ext.to_str()) {
        Some("svg") => from_svg(&data, px),
        Some("png") => from_png(&data, px),
        _ => None,
    }
}

fn from_png(data: &[u8], px: u32) -> Option<Icon> {
    let picture = image::load_from_memory_with_format(data, image::ImageFormat::Png).ok()?;
    if picture.width() > 1024 || picture.height() > 1024 {
        return None;
    }
    let mut rgba = picture.to_rgba8();
    if rgba.width() != px || rgba.height() != px {
        rgba = image::imageops::resize(&rgba, px, px, image::imageops::FilterType::Triangle);
    }
    Some(Icon {
        width: px,
        height: px,
        rgba: rgba.into_raw(),
    })
}

fn from_svg(data: &[u8], px: u32) -> Option<Icon> {
    let tree = resvg::usvg::Tree::from_data(data, &resvg::usvg::Options::default()).ok()?;
    let size = tree.size();
    if size.width() <= 0.0 || size.height() <= 0.0 {
        return None;
    }
    let mut pixmap = resvg::tiny_skia::Pixmap::new(px, px)?;
    let scale = (px as f32 / size.width()).min(px as f32 / size.height());
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let rgba = pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let straight = pixel.demultiply();
            [
                straight.red(),
                straight.green(),
                straight.blue(),
                straight.alpha(),
            ]
        })
        .collect();
    Some(Icon {
        width: px,
        height: px,
        rgba,
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn system() -> &'static Desktop {
    use std::sync::OnceLock;
    static DESKTOP: OnceLock<Desktop> = OnceLock::new();
    DESKTOP.get_or_init(|| {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let data_home = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|home| home.join(".local/share")));
        let config_home = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|home| home.join(".config")));
        let shared = std::env::var("XDG_DATA_DIRS")
            .ok()
            .filter(|dirs| !dirs.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        let mut data_dirs: Vec<PathBuf> = data_home.into_iter().collect();
        data_dirs.extend(
            shared
                .split(':')
                .filter(|dir| !dir.is_empty())
                .map(PathBuf::from),
        );
        let mut icon_dirs: Vec<PathBuf> = home.iter().map(|home| home.join(".icons")).collect();
        icon_dirs.extend(data_dirs.iter().map(|dir| dir.join("icons")));
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        let mut wanted = Vec::new();
        let kde = desktop.to_uppercase().contains("KDE");
        if let Some(config) = &config_home {
            let from_kde = read_text(&config.join("kdeglobals"))
                .and_then(|text| setting(&text, "Icons", "Theme"));
            let from_gtk = read_text(&config.join("gtk-3.0/settings.ini"))
                .and_then(|text| setting(&text, "Settings", "gtk-icon-theme-name"));
            if kde {
                wanted.extend(from_kde);
                wanted.extend(from_gtk);
            } else {
                wanted.extend(gsettings_theme());
                wanted.extend(from_gtk);
                wanted.extend(from_kde);
            }
        }
        if kde {
            wanted.extend(["breeze".into(), "Adwaita".into()]);
        } else {
            wanted.extend(["Adwaita".into(), "breeze".into()]);
        }
        Desktop::new(&data_dirs, &icon_dirs, &wanted)
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
fn gsettings_theme() -> Option<String> {
    let out = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "icon-theme"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let name = text.trim().trim_matches('\'').to_string();
    (out.status.success() && !name.is_empty()).then_some(name)
}

#[cfg_attr(not(all(unix, not(target_os = "macos"))), allow(dead_code))]
fn setting(text: &str, section: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for line in text.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            inside = name == section;
            continue;
        }
        if inside {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim() == key {
                    let value = v.trim().trim_matches('"').to_string();
                    return (!value.is_empty()).then_some(value);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Fixture {
            // The clock alone is not unique: tests run in parallel, and on
            // macOS two of them starting in the same microsecond shared a
            // folder that the first to finish then deleted under the other.
            static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let unique = format!(
                "arca-icons-{}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            );
            let root = std::env::temp_dir().join(unique);
            std::fs::create_dir_all(&root).unwrap();
            Fixture(root)
        }

        fn put(&self, path: &str, data: &[u8]) {
            let full = self.0.join(path);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, data).unwrap();
        }

        fn desktop(&self, theme: &str) -> Desktop {
            let data = self.0.join("share");
            Desktop::new(
                std::slice::from_ref(&data),
                &[data.join("icons")],
                &[theme.to_string()],
            )
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn png(px: u32, colour: [u8; 4]) -> Vec<u8> {
        let picture = image::RgbaImage::from_pixel(px, px, image::Rgba(colour));
        let mut out = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    const SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="#ff0000"/></svg>"##;

    fn theme(fixture: &Fixture) {
        fixture.put(
            "share/mime/globs2",
            b"# comment\n50:text/plain:*.txt\n50:application/zip:*.zip\n60:application/x-tar:*.TAR\n40:text/x-c:*.C:cs\n10:text/x-weird:*.zip\n",
        );
        fixture.put(
            "share/mime/generic-icons",
            b"application/zip:package-x-generic\napplication/x-tar:package-x-generic\n",
        );
        fixture.put(
            "share/icons/Mine/index.theme",
            b"[Icon Theme]\nName=Mine\nInherits=Base\nDirectories=16x16/mimetypes,32x32/mimetypes,scalable/places,16x16@2/mimetypes,symbolic/mimetypes\n\n[16x16/mimetypes]\nSize=16\nType=Fixed\n\n[32x32/mimetypes]\nSize=32\nType=Fixed\n\n[scalable/places]\nSize=16\nMinSize=8\nMaxSize=512\nType=Scalable\n\n[16x16@2/mimetypes]\nSize=16\nScale=2\nType=Fixed\n\n[symbolic/mimetypes]\nSize=16\nType=Scalable\nMinSize=8\nMaxSize=512\n",
        );
        fixture.put(
            "share/icons/Mine/16x16/mimetypes/text-plain.png",
            &png(16, [0, 0, 255, 255]),
        );
        fixture.put(
            "share/icons/Mine/32x32/mimetypes/text-plain.png",
            &png(32, [0, 255, 0, 255]),
        );
        fixture.put(
            "share/icons/Mine/16x16/mimetypes/text-x-generic.png",
            &png(16, [9, 9, 9, 255]),
        );
        fixture.put("share/icons/Mine/scalable/places/folder.svg", SVG);
        fixture.put(
            "share/icons/Base/index.theme",
            b"[Icon Theme]\nName=Base\nDirectories=16x16/mimetypes\n\n[16x16/mimetypes]\nSize=16\nType=Threshold\n",
        );
        fixture.put(
            "share/icons/Base/16x16/mimetypes/package-x-generic.png",
            &png(16, [1, 2, 3, 255]),
        );
        fixture.put(
            "share/icons/hicolor/index.theme",
            b"[Icon Theme]\nName=Hicolor\nDirectories=16x16/mimetypes\n\n[16x16/mimetypes]\nSize=16\nType=Threshold\n",
        );
        fixture.put(
            "share/icons/hicolor/16x16/mimetypes/application-zip.png",
            &png(16, [7, 7, 7, 255]),
        );
    }

    #[test]
    fn the_extension_finds_its_type_and_the_names_go_from_exact_to_generic() {
        let fixture = Fixture::new();
        theme(&fixture);
        let desktop = fixture.desktop("Mine");
        let names = desktop.names("Notes.TXT", false);
        assert_eq!(names[0], "text-plain");
        assert!(names.contains(&"text-x-generic".to_string()));
        let zip = desktop.names("a.zip", false);
        assert_eq!(
            zip,
            [
                "application-zip",
                "package-x-generic",
                "application-x-generic"
            ]
        );
        assert_eq!(desktop.names("x.tar", false)[0], "application-x-tar");
        assert!(desktop.names("x.c", false).is_empty());
        assert_eq!(desktop.names("x.C", false)[0], "text-x-c");
        assert_eq!(desktop.names("anything", true), ["folder"]);
        assert!(desktop.names("README", false).is_empty());
    }

    #[test]
    fn the_closest_size_wins_and_the_theme_beats_hicolor() {
        let fixture = Fixture::new();
        theme(&fixture);
        let desktop = fixture.desktop("Mine");
        let small = desktop.lookup("a.txt", false, 16).unwrap();
        assert_eq!(&small.rgba[..4], [0, 0, 255, 255]);
        let large = desktop.lookup("a.txt", false, 30).unwrap();
        assert_eq!((large.width, &large.rgba[..4]), (30, &[0, 255, 0, 255][..]));
        let zip = desktop.lookup("a.zip", false, 16).unwrap();
        assert_eq!(
            &zip.rgba[..4],
            [1, 2, 3, 255],
            "the theme's generic icon comes before hicolor's"
        );
        let folder = desktop.lookup("dir", true, 20).unwrap();
        assert_eq!((folder.width, folder.height), (20, 20));
        assert_eq!(&folder.rgba[..4], [255, 0, 0, 255]);
    }

    #[test]
    fn a_missing_theme_falls_back_to_hicolor_and_then_to_nothing() {
        let fixture = Fixture::new();
        theme(&fixture);
        let desktop = fixture.desktop("Absent");
        let zip = desktop.lookup("a.zip", false, 16).unwrap();
        assert_eq!(&zip.rgba[..4], [7, 7, 7, 255]);
        assert!(desktop.lookup("a.txt", false, 16).is_none());
        let empty = Desktop::new(&[], &[], &[]);
        assert!(empty.lookup("a.txt", false, 16).is_none());
    }

    #[test]
    fn broken_files_and_hostile_names_give_nothing_and_do_not_panic() {
        let fixture = Fixture::new();
        theme(&fixture);
        fixture.put(
            "share/icons/Mine/16x16/mimetypes/text-plain.png",
            b"\x89PNG\r\n\x1a\nnot really",
        );
        fixture.put("share/icons/Mine/scalable/places/folder.svg", b"<svg");
        fixture.put(
            "share/mime/globs2",
            b"::\n:a:\nx:y:*.z\n50:bad:*.q\n50:text/plain:*\n",
        );
        let desktop = fixture.desktop("../Mine");
        for name in [
            "",
            ".",
            "..",
            "../../etc/passwd",
            "a/b/../c.txt",
            "x.",
            "ñ.txt",
            "🙂.zip",
        ] {
            let _ = desktop.lookup(name, false, 16);
            let _ = desktop.lookup(name, true, 16);
        }
        let desktop = fixture.desktop("Mine");
        let fallback = desktop.lookup("a.txt", false, 16).unwrap();
        assert_eq!(&fallback.rgba[..4], [9, 9, 9, 255]);
        assert!(desktop.lookup("dir", true, 16).is_none());
        assert!(load(&fixture.0.join("missing.png"), 16).is_none());
        assert!(from_png(b"", 16).is_none());
        assert!(from_svg(b"", 16).is_none());
        assert!(
            parse_index("[Icon Theme]\nDirectories=../up,/abs,ok\n[ok]\nSize=x\n")
                .0
                .is_empty()
        );
    }

    #[test]
    fn the_theme_name_is_read_from_the_settings_files() {
        let gtk = "[Settings]\ngtk-theme-name=Adwaita\ngtk-icon-theme-name = Papirus\n";
        assert_eq!(
            setting(gtk, "Settings", "gtk-icon-theme-name").as_deref(),
            Some("Papirus")
        );
        let kde = "[General]\nTheme=wrong\n[Icons]\nTheme=breeze-dark\n";
        assert_eq!(
            setting(kde, "Icons", "Theme").as_deref(),
            Some("breeze-dark")
        );
        assert_eq!(setting("", "Icons", "Theme"), None);
    }
}
