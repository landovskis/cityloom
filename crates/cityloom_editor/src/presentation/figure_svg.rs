//! A flat figure (`cityloom_report::Figure`, the report's) as an SVG picture, for the present page. No DOM: the text is
//! the view's to put in the page, so the label is escaped here.

use std::fmt::Write;

use cityloom_report::{Figure, Item, Rgb};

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

/// The words of `figure`, the names of its streets, each once and in the order they are drawn: what `svg` leaves out,
/// for the page to write where it can be read.
pub fn names(figure: &Figure) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for item in &figure.items {
        if let Item::Text { text, .. } = item
            && !names.contains(text)
        {
            names.push(text.clone());
        }
    }
    names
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
        // a figure's words would be a few pixels high on a stage: `names` gives them to the page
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
