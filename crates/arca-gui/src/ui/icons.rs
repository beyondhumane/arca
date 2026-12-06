use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

type Key = (String, u32);

struct Cache {
    textures: HashMap<Key, Option<egui::TextureHandle>>,
    pending: HashSet<Key>,
    ask: Sender<(Key, String, bool)>,
    answers: Receiver<(Key, Option<arca_icons::Icon>)>,
}

#[derive(Clone)]
struct Shared(Arc<Mutex<Cache>>);

fn cache_id() -> egui::Id {
    egui::Id::new("arca-system-icons")
}

fn enabled_id() -> egui::Id {
    egui::Id::new("arca-system-icons-on")
}

fn shared(ctx: &egui::Context) -> Shared {
    if let Some(found) = ctx.data(|data| data.get_temp::<Shared>(cache_id())) {
        return found;
    }
    let (ask, questions) = channel::<(Key, String, bool)>();
    let (reply, answers) = channel();
    let waker = ctx.clone();
    std::thread::Builder::new()
        .name("arca-icons".into())
        .spawn(move || {
            for (key, name, is_dir) in questions {
                let icon = arca_icons::lookup(&name, is_dir, key.1);
                if reply.send((key, icon)).is_err() {
                    break;
                }
                waker.request_repaint();
            }
        })
        .ok();
    let made = Shared(Arc::new(Mutex::new(Cache {
        textures: HashMap::new(),
        pending: HashSet::new(),
        ask,
        answers,
    })));
    ctx.data_mut(|data| data.insert_temp(cache_id(), made.clone()));
    made
}

pub(crate) fn publish(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|data| data.insert_temp(enabled_id(), on));
    if !on {
        return;
    }
    let cache = shared(ctx);
    let Ok(mut cache) = cache.0.lock() else {
        return;
    };
    while let Ok((key, icon)) = cache.answers.try_recv() {
        cache.pending.remove(&key);
        let texture = icon
            .filter(|icon| icon.rgba.len() == (icon.width * icon.height * 4) as usize)
            .map(|icon| {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [icon.width as usize, icon.height as usize],
                    &icon.rgba,
                );
                ctx.load_texture(
                    format!("icon:{}:{}", key.0, key.1),
                    image,
                    egui::TextureOptions::LINEAR,
                )
            });
        cache.textures.insert(key, texture);
    }
}

pub(crate) fn pixels(ctx: &egui::Context, points: f32) -> u32 {
    (points * ctx.pixels_per_point()).ceil().clamp(8.0, 256.0) as u32
}

pub(crate) fn system_icon(
    ctx: &egui::Context,
    name: &str,
    is_dir: bool,
    points: f32,
) -> Option<egui::TextureHandle> {
    if !ctx.data(|data| data.get_temp::<bool>(enabled_id()).unwrap_or(false)) {
        return None;
    }
    let key = (arca_icons::cache_key(name, is_dir), pixels(ctx, points));
    let cache = shared(ctx);
    let mut cache = cache.0.lock().ok()?;
    if let Some(found) = cache.textures.get(&key) {
        return found.clone();
    }
    if cache.pending.insert(key.clone()) {
        let _ = cache.ask.send((key, name.to_string(), is_dir));
    }
    None
}

pub(crate) fn paint(
    painter: &egui::Painter,
    texture: &egui::TextureHandle,
    center: egui::Pos2,
    points: f32,
    faded: bool,
) {
    let rect = egui::Rect::from_center_size(center, egui::vec2(points, points));
    let tint = if faded {
        egui::Color32::from_white_alpha(128)
    } else {
        egui::Color32::WHITE
    };
    painter.image(
        texture.id(),
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        tint,
    );
}
