//! The Rafiqi tab: his picture, and buttons that call him down under the
//! island to do what he does.

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

use crate::config::Rgba;
use crate::events::AppEvent;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::prayer::{Kind, Prayer};
use crate::render::image::{decode_art, upload_pbgra};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const GAP: f32 = 6.0;
const FIGURE_W: f32 = 130.0;

/// What each button says, and what he then does.
const DOES: [(&str, Kind); 12] = [
    ("سلّم عليّا", Kind::Hello),
    ("احتفل معايا", Kind::Cheer),
    ("أذكار الصباح", Kind::Morning),
    ("أذكار المساء", Kind::Evening),
    ("صلاة الضحى", Kind::Duha),
    ("الأذان", Kind::Adhan(Prayer::Dhuhr)),
    ("أذكار بعد الصلاة", Kind::After(Prayer::Dhuhr)),
    ("قبل النوم", Kind::Sleep),
    ("سورة الكهف", Kind::Kahf),
    ("صلاة الجمعة", Kind::Jumua),
    ("هات آية", Kind::Ayah),
    ("هات ذكر", Kind::Zikr),
];

#[derive(Default)]
pub struct RafiqiPanel {
    figure: Option<ID2D1Bitmap1>,
}

impl Panel for RafiqiPanel {
    fn id(&self) -> PanelId {
        PanelId::Rafiqi
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.figure = match super::custom::cut("idle") {
            Some(cut) => {
                let ((w, h), px) = super::custom::fit(&cut, 400);
                upload_pbgra(ctx.dev, w, h, &px).ok()
            }
            None => decode_art(ctx.dev, include_bytes!("../../res/rafiqi/idle_0.png"), 400).ok().map(|a| a.bitmap),
        };
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.figure = None;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        if let Some(bmp) = &self.figure {
            let size = unsafe { bmp.GetSize() };
            let scale = (FIGURE_W / size.width).min(area.h / size.height);
            let (w, h) = (size.width * scale, size.height * scale);
            p.scaled_image(bmp, RectF { x: area.x + (FIGURE_W - w) / 2.0, y: area.y + area.h - h, w, h });
        }
        let grid = RectF { x: area.x + FIGURE_W + GAP, w: area.w - FIGURE_W - GAP, ..area };
        let rows = DOES.len().div_ceil(2);
        let w = (grid.w - GAP) / 2.0;
        let h = (grid.h - GAP * (rows - 1) as f32) / rows as f32;
        let st = TextStyle { size: 12.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() };
        for (i, (label, _)) in DOES.iter().enumerate() {
            // Read from the right.
            let x = grid.x + (1 - i % 2) as f32 * (w + GAP);
            let r = RectF { x, y: grid.y + (i / 2) as f32 * (h + GAP), w, h };
            let Rgba(cr, cg, cb, _) = theme.text;
            p.round_rect(r, 10.0, Rgba(cr, cg, cb, 0x17));
            p.text(label, r, &st);
            hits.push(HitRegion { rect: r, action: Action::Rafiqi(i), drag: false });
        }
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Rafiqi(i) = a else { return false };
        if let Some((_, kind)) = DOES.get(*i) {
            // He comes under the closed island, so it closes first.
            ctx.tx.send(AppEvent::CloseIsland);
            ctx.tx.send(AppEvent::Summon(*kind));
        }
        false
    }

    fn on_event(&mut self, _e: &AppEvent, _ctx: &mut Ctx) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "draws a picture"]
    fn picture_rafiqi() {
        let mut r = RafiqiPanel::default();
        crate::ui::painter::shot::tab(PanelId::Rafiqi, |p, area, hits| r.draw(p, area, hits));
    }
}
