//! A flat figure (`cityloom_report::Figure`, the report's) as an SVG picture, for the present page. No DOM: the text is
//! the view's to put in the page, so the label is escaped here.

use std::fmt::Write;

use cityloom_report::{Figure, Item, Rgb};

use cityloom_util_draw_model::flat::text_width;

/// `figure`'s shapes, without its words, as an `<svg>` element that a screen reader reads as the one image `label`.
pub fn svg(figure: &Figure, label: &str) -> String {
    let mut out =
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {} {}\" role=\"img\" aria-label=\"{}\">", figure.width, figure.height, escaped(label));
    for item in &figure.items {
        // writing to a String cannot fail
        let _ = write_item(&mut out, item);
    }
    out.push_str("</svg>");
    out
}

/// A word of a figure and where its middle is, as percentages of the figure's width and height.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub text: String,
    pub left: f32,
    pub top: f32,
}

/// The words of `figure`, the names of its streets, each where it is drawn: what `svg` leaves out, for the page to
/// write over the picture at a size that can be read.
pub fn labels(figure: &Figure) -> Vec<Label> {
    let share = |at: f32, of: f32| if of > 0.0 { (at / of * 100.0).clamp(0.0, 100.0) } else { 50.0 };
    let label = |item: &Item| match item {
        // `at` is the left of the baseline; a word's middle is half its width along and about a third of its size up
        Item::Text { at: (x, y), size, text, .. } => {
            Some(Label { text: text.clone(), left: share(x + text_width(text, *size) / 2.0, figure.width), top: share(y - size * 0.3, figure.height) })
        }
        _ => None,
    };
    figure.items.iter().filter_map(label).collect()
}

fn write_item(out: &mut String, item: &Item) -> std::fmt::Result {
    match item {
        Item::Poly { pts, fill, stroke } => {
            write!(out, "<polygon points=\"{}\" fill=\"{}\"", points(pts), hex(*fill))?;
            if let Some((color, width)) = stroke {
                write!(out, " stroke=\"{}\" stroke-width=\"{width}\"", hex(*color))?;
            }
            write!(out, "/>")
        }
        Item::Line { pts, color, width } => {
            write!(out, "<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{width}\"/>", points(pts), hex(*color))
        }
        // a figure's words would be a few pixels high on a stage: `labels` gives them to the page
        Item::Text { .. } => Ok(()),
    }
}

fn points(pts: &[(f32, f32)]) -> String {
    pts.iter().map(|(x, y)| format!("{x},{y}")).collect::<Vec<_>>().join(" ")
}

fn hex(Rgb(r, g, b): Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// `text` as it is written in an element or a quoted attribute.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}
