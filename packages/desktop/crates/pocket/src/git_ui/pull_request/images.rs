use super::PrSide;
use super::body::{Block, Picture, blocks};
use git::github::{self, Pr};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use image::{ImageFormat, ImageReader};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;
use theme::*;

const SINGLE_MAX_H: f32 = 220.;
const TILE_H: f32 = 104.;
/// Tiles a group shows; the last one counts the rest.
const TILES: usize = 4;

/// Thumbnail bounds by group and place in it.
type Drawn = HashMap<(SharedString, usize), Bounds<Pixels>>;

/// An image saved to disk, with its size in pixels.
pub(crate) struct Saved {
    pub(crate) path: PathBuf,
    /// The first frame of a GIF, so a thumbnail doesn't redraw the window for every frame; the image itself otherwise.
    pub(crate) still: PathBuf,
    pub(crate) size: (f32, f32),
    pub(crate) gif: bool,
}

pub(crate) enum Load<'a> {
    Waiting,
    Ready(&'a Saved),
    Failed,
}

/// The PR's images saved so far, and those that won't load.
#[derive(Default)]
pub(crate) struct Images {
    asked: HashSet<String>,
    saved: HashMap<String, Saved>,
    failed: HashSet<String>,
    /// Where each thumbnail was last drawn, by its group and place in it, for the preview to grow from.
    pub(super) drawn: Rc<RefCell<Drawn>>,
}

impl Load<'_> {
    pub(crate) fn is_failed(&self) -> bool {
        matches!(self, Load::Failed)
    }
}

impl Images {
    pub(crate) fn load(&self, url: &str) -> Load<'_> {
        match self.saved.get(url) {
            Some(saved) => Load::Ready(saved),
            None if self.failed.contains(url) => Load::Failed,
            None => Load::Waiting,
        }
    }

    pub(crate) fn insert(&mut self, url: String, saved: Saved) {
        self.asked.insert(url.clone());
        self.saved.insert(url, saved);
    }

    /// Those of `urls` not asked for before, now marked asked, so each is fetched once a run.
    fn ask(&mut self, urls: impl IntoIterator<Item = String>) -> Vec<String> {
        urls.into_iter().filter(|u| self.asked.insert(u.clone())).collect()
    }
}

/// Every image the PR's description, reviews and comments show.
fn pictures_of(pr: &Pr) -> Vec<String> {
    let bodies = [pr.body.as_str()].into_iter().chain(pr.notes.iter().map(|n| n.body.as_str())).chain(pr.submitted.iter().map(|s| s.body.as_str()));
    bodies
        .flat_map(blocks)
        .filter_map(|b| match b {
            Block::Pictures(p) => Some(p),
            _ => None,
        })
        .flatten()
        .map(|p| p.url)
        .collect()
}

/// Downloads `url` into `dir`, named by a hash of the address, and reads its size; a GIF also gets a still of its first frame.
fn save(url: &str, dir: &Path) -> Option<Saved> {
    std::fs::create_dir_all(dir).ok()?;
    let mut hash = DefaultHasher::new();
    url.hash(&mut hash);
    let path = dir.join(format!("{:016x}", hash.finish()));
    if !github::fetch_image(url, &path) {
        return None;
    }
    let reader = ImageReader::open(&path).ok()?.with_guessed_format().ok()?;
    let gif = reader.format() == Some(ImageFormat::Gif);
    let (w, h) = reader.into_dimensions().ok()?;
    let still = if gif { path.with_extension("png") } else { path.clone() };
    if gif && !still.exists() {
        image::open(&path).ok()?.save_with_format(&still, ImageFormat::Png).ok()?;
    }
    Some(Saved { path, still, size: (w as f32, h as f32), gif })
}

impl PrSide {
    pub(crate) fn fetch_images(&mut self, pr: &Pr, dir: PathBuf, cx: &mut Context<Self>) {
        for url in self.images.ask(pictures_of(pr)) {
            if !github::image_fetchable(&url, &pr.url) {
                self.images.failed.insert(url);
                continue;
            }
            let dir = dir.clone();
            let task = cx.background_executor().spawn({
                let url = url.clone();
                async move { save(&url, &dir) }
            });
            cx.spawn(async move |this, cx| {
                let saved = task.await;
                this.update(cx, |p, cx| {
                    match saved {
                        Some(saved) => p.images.insert(url, saved),
                        None => {
                            p.images.failed.insert(url);
                        }
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    /// A group of images: one full width, more two to a row, a lone last one spanning the row, and past four, `+N` on the last.
    pub(super) fn pictures(&self, group: &str, pictures: &[Picture], cx: &mut Context<Self>) -> AnyElement {
        let group = SharedString::from(group.to_string());
        let shown = pictures.len().min(TILES);
        let more = pictures.len() - shown;
        if pictures.len() == 1 {
            return div().mt(px(6.)).mb(px(2.)).child(self.picture(&group, pictures, 0, None, cx)).into_any_element();
        }
        let tiles: Vec<AnyElement> = (0..shown)
            .map(|i| {
                let more = (i == shown - 1 && more > 0).then_some(more);
                div().h(px(TILE_H)).flex_1().min_w_0().child(self.picture(&group, pictures, i, more, cx)).into_any_element()
            })
            .collect();
        let mut tiles = tiles.into_iter();
        let mut rows = Vec::new();
        while let Some(first) = tiles.next() {
            rows.push(div().flex().gap(px(6.)).child(first).children(tiles.next()));
        }
        div().mt(px(6.)).mb(px(2.)).flex().flex_col().gap(px(6.)).children(rows).into_any_element()
    }

    /// One image of a group: its shimmer while it loads, the picture fading in, or what it was meant to show.
    fn picture(&self, group: &SharedString, pictures: &[Picture], i: usize, more: Option<usize>, cx: &mut Context<Self>) -> AnyElement {
        let p = &pictures[i];
        let tile = pictures.len() > 1;
        let frame = div()
            .id(SharedString::from(format!("pr-im:{group}:{i}")))
            .relative()
            .w_full()
            .h_full()
            .overflow_hidden()
            .rounded(px(10.))
            .border_1()
            .border_color(SEPARATOR)
            .bg(FILL_2);
        match self.images.load(&p.url) {
            Load::Ready(saved) => {
                let (w, h) = saved.size;
                let drawn = self.images.drawn.clone();
                let key = (group.clone(), i);
                let probe = canvas(
                    move |b, _, _| {
                        drawn.borrow_mut().insert(key.clone(), b);
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0();
                let list = pictures.to_vec();
                let picture = img(saved.still.clone()).size_full().object_fit(ObjectFit::Cover).with_animation(
                    SharedString::from(format!("pr-im-in:{}", p.url)),
                    Animation::new(Duration::from_millis(300)).with_easing(ui::ease::css_ease()),
                    |e, t| e.opacity(t),
                );
                let group_name = group.clone();
                frame
                    .when(!tile, |d| d.h_auto().aspect_ratio(w / h.max(1.)).max_h(px(SINGLE_MAX_H)))
                    .group(SharedString::from(format!("pr-im-g:{group}:{i}")))
                    .cursor_pointer()
                    .child(picture)
                    .child(div().absolute().inset_0().group_hover(SharedString::from(format!("pr-im-g:{group}:{i}")), |s| s.bg(hsla(0., 0., 1., 0.07))))
                    .children(saved.gif.then(|| {
                        div()
                            .absolute()
                            .left(px(7.))
                            .bottom(px(7.))
                            .px(px(5.))
                            .py(px(1.))
                            .rounded(px(4.))
                            .bg(rgba(0x000000a8))
                            .text_color(gpui_kit::white())
                            .text_size(px(10.))
                            .line_height(px(14.))
                            .font_weight(FontWeight::BOLD)
                            .child("GIF")
                    }))
                    .children(more.map(|n| {
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(rgba(0x0a0a0a8f))
                            .text_color(gpui_kit::white())
                            .text_size(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("+{n}"))
                    }))
                    .child(probe)
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_lightbox(group_name.clone(), list.clone(), i, window, cx)))
                    .into_any_element()
            }
            Load::Waiting => frame
                .when(!tile, |d| d.h(px(160.)))
                .bg(FILL_1)
                .with_animation(SharedString::from(format!("pr-im-wait:{group}:{i}")), Animation::new(Duration::from_millis(1300)).repeat(), |d, t| {
                    d.opacity(1. - 0.4 * (1. - (2. * t - 1.).abs()))
                })
                .into_any_element(),
            Load::Failed => {
                let url = p.url.clone();
                let open = super::side::icon_button(SharedString::from(format!("pr-im-open:{group}:{i}")), icon("external", 16., TEXT_2))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_pr(url.clone(), window, cx)));
                let text = div()
                    .min_w_0()
                    .child(div().text_size(px(13.)).line_height(px(17.)).font_weight(FontWeight::MEDIUM).text_color(TEXT).child("Image unavailable"))
                    .child(div().text_size(px(12.)).line_height(px(16.)).text_color(TEXT_2).truncate().child(p.alt.clone()));
                if tile {
                    frame
                        .flex()
                        .flex_col()
                        .justify_end()
                        .gap(px(6.))
                        .p(px(10.))
                        .child(icon("image-off", 18., TEXT_3))
                        .child(text.w_full())
                        .child(div().absolute().top(px(4.)).right(px(4.)).child(open))
                        .into_any_element()
                } else {
                    frame
                        .h_auto()
                        .min_h(px(52.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .pl(px(12.))
                        .pr(px(6.))
                        .py(px(8.))
                        .child(icon("image-off", 18., TEXT_3))
                        .child(text.flex_1())
                        .child(open)
                        .into_any_element()
                }
            }
        }
    }
}
