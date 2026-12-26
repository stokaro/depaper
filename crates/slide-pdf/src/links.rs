//! Links to other slides and to the web.
//!
//! Goes back to the crate `deckcraft-pdf`, see `licenses/deckcraft-MIT.txt`.

use deckcraft_model::Presentation;
use deckcraft_model::text::{Action, safe_url};
use deckcraft_render::PlacedLink;
use krilla::action::{Action as PdfAction, LinkAction};
use krilla::annotation::{Annotation, LinkAnnotation, Target};
use krilla::destination::{Destination, XyzDestination};
use krilla::geom::{Point, Rect};
use kurbo::Rect as Area;

/// `pages` has the slide of each page. A link that starts a program or opens a
/// file is only its text.
pub fn of(presentation: &Presentation, slide: usize, pages: &[usize]) -> Vec<Annotation> {
    let size = presentation.slide_size;
    let page = Area::new(0.0, 0.0, size.width, size.height);
    let links = deckcraft_render::place_slide(presentation, slide).links;
    let links = links.into_iter().filter_map(|link| {
        let target = target(presentation, slide, pages, &link)?;
        let area = link.rect.intersect(page);
        let area = Rect::from_ltrb(
            area.x0 as f32,
            area.y0 as f32,
            area.x1 as f32,
            area.y1 as f32,
        )?;
        let words = Some(link.link.tooltip).filter(|words| !words.is_empty());
        Some(Annotation::new_link(
            LinkAnnotation::new(area, target),
            words,
        ))
    });
    links.collect()
}

fn target(
    presentation: &Presentation,
    slide: usize,
    pages: &[usize],
    link: &PlacedLink,
) -> Option<Target> {
    let slides = &presentation.slides;
    let slide = match &link.link.action {
        Action::Url { url } if safe_url(url) => {
            let link = LinkAction::new(url.clone());
            return Some(Target::Action(PdfAction::Link(link)));
        }
        Action::Slide { slide } => slides.iter().position(|it| it.id == *slide)?,
        Action::NextSlide => slide + 1,
        Action::PreviousSlide => slide.checked_sub(1)?,
        Action::FirstSlide => 0,
        Action::LastSlide => slides.len().checked_sub(1)?,
        _ => return None,
    };
    let page = pages.iter().position(|it| *it == slide)?;
    let place = XyzDestination::new(page, Point::from_xy(0.0, 0.0));
    Some(Target::Destination(Destination::Xyz(place)))
}
