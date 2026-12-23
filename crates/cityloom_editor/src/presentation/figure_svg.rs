//! A flat figure (`cityloom_report::Figure`, the report's) as an SVG picture, for the present page. No DOM: the text is
//! the view's to put in the page, so every word in it is escaped here.

use std::fmt::Write;

use cityloom_report::{Figure, Item, Rgb};

/// `figure` as an `<svg>` element that a screen reader reads as the one image `label`.
pub fn svg(figure: &Figure, label: &str) -> String {
    let mut out =
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {} {}\" role=\"img\" aria-label=\"{}\">", figure.width, figure.height, escaped(label));
    for item in &figure.items {
        // writing to a String cannot fail
        let _ = match item {
            Item::Poly { pts, fill, stroke } => {
                let _ = write!(out, "<polygon points=\"{}\" fill=\"{}\"", points(pts), hex(*fill));
                match stroke {
                    Some((color, width)) => write!(out, " stroke=\"{}\" stroke-width=\"{width}\"/>", hex(*color)),
                    None => write!(out, "/>"),
                }
            }
            Item::Line { pts, color, width } => {
                write!(out, "<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{width}\"/>", points(pts), hex(*color))
            }
            Item::Text { at: (x, y), size, color, text } => {
                write!(out, "<text x=\"{x}\" y=\"{y}\" font-size=\"{size}\" font-family=\"sans-serif\" fill=\"{}\">{}</text>", hex(*color), escaped(text))
            }
        };
    }
    out.push_str("</svg>");
    out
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
