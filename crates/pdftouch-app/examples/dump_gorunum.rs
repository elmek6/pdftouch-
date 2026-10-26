//! Dump the page view's arithmetic (`view.rs`) for `tools/karsilastir_gorunum.py`.
//!
//! Usage: `cargo run --release -p pdftouch-app --example dump_gorunum < cases.txt`
//!
//! Every float goes in and out as its raw `f64` bits in hex. A matrix is six floats
//! (`a b c d e f`, PDFium's device map), a box is `x y w h` (left, top, width, height in view
//! pixels), an object is `<KIND> <left> <bottom> <right> <top>` in page points, and `hidden`
//! is a comma list of kind names or `-`. Input lines and their output:
//!
//! - `OBJ <matrix> <zoom> <l> <b> <r> <t>` -> `OBJ <x y w h>` (`object_rect`)
//! - `HITS <matrix> <zoom> <px> <py> <hidden> <n> <object>...` -> `HITS <indices>` (`hits`)
//! - `BAND <matrix> <zoom> <x y w h> <hidden> <n> <object>...` -> `BAND <indices>` (`band_hits`)
//! - `HANDLE <x y w h> <px> <py>` -> `HANDLE <hx> <hy>|NONE` (`selection_rect` + `handle_at`)
//! - `DRAG <dx> <dy> <shift>` -> `DRAG <dx> <dy>` (`drag_offset`)
//! - `RESIZE <hx> <hy> <x y w h> <dx> <dy> <shift> <matrix> <zoom>` ->
//!   `RESIZE <sx> <sy> <ax> <ay> <x y w h> <matrix>|SINGULAR` (`resize_scale`,
//!   `resized_rect`, `resize_matrix`)

#![allow(clippy::print_stdout)]

use std::collections::BTreeSet;
use std::io::{self, BufRead};

use pdftouch_app::view::{
    Handle, Modifiers, Objects, Point, Rect, band_hits, drag_offset, handle_at, hits, object_rect,
    resize_matrix, resize_scale, resized_rect, selection_rect, view_matrix,
};
use pdftouch_core::kinds::Kind;
use pdftouch_core::matrix::Matrix;

fn f(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

struct Fields<'a>(std::slice::Iter<'a, &'a str>);

impl Fields<'_> {
    fn text(&mut self) -> &str {
        self.0.next().expect("field is there")
    }
    fn float(&mut self) -> f64 {
        f64::from_bits(u64::from_str_radix(self.text(), 16).expect("float bits are hex"))
    }
    fn int(&mut self) -> i64 {
        self.text().parse().expect("integer field")
    }
    fn matrix(&mut self) -> Matrix {
        Matrix::new(
            self.float(),
            self.float(),
            self.float(),
            self.float(),
            self.float(),
            self.float(),
        )
    }
    fn view(&mut self) -> (Matrix, f64) {
        let device = self.matrix();
        let zoom = self.float();
        (view_matrix(device, zoom), zoom)
    }
    fn rect(&mut self) -> Rect {
        let (x, y, w, h) = (self.float(), self.float(), self.float(), self.float());
        Rect {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        }
    }
    fn hidden(&mut self) -> BTreeSet<Kind> {
        match self.text() {
            "-" => BTreeSet::new(),
            names => names.split(',').filter_map(Kind::parse).collect(),
        }
    }
    fn objects(&mut self) -> (Vec<Kind>, Vec<[f64; 4]>) {
        let count = self.int();
        let mut kinds = Vec::new();
        let mut bounds = Vec::new();
        for _ in 0..count {
            kinds.push(Kind::parse(self.text()).expect("kind name"));
            bounds.push([self.float(), self.float(), self.float(), self.float()]);
        }
        (kinds, bounds)
    }
}

fn rect_text(rect: &Rect) -> String {
    format!(
        "{} {} {} {}",
        f(rect.left),
        f(rect.top),
        f(rect.width()),
        f(rect.height())
    )
}

fn list(indices: &[usize]) -> String {
    let parts: Vec<String> = indices.iter().map(usize::to_string).collect();
    if parts.is_empty() {
        "-".to_owned()
    } else {
        parts.join(",")
    }
}

fn shift(on: i64) -> Modifiers {
    Modifiers {
        shift: on != 0,
        ..Modifiers::default()
    }
}

fn main() {
    for line in io::stdin().lock().lines() {
        let line = line.expect("stdin is readable");
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some((command, rest)) = words.split_first() else {
            continue;
        };
        let mut fields = Fields(rest.iter());
        match *command {
            "OBJ" => {
                let (view, _) = fields.view();
                let bounds = [
                    fields.float(),
                    fields.float(),
                    fields.float(),
                    fields.float(),
                ];
                println!("OBJ {}", rect_text(&object_rect(view, bounds)));
            }
            "HITS" => {
                let (view, zoom) = fields.view();
                let at = Point::new(fields.float(), fields.float());
                let hidden = fields.hidden();
                let (kinds, bounds) = fields.objects();
                let objects = Objects {
                    kinds: &kinds,
                    bounds: &bounds,
                    hidden: &hidden,
                };
                println!("HITS {}", list(&hits(view, zoom, at, objects)));
            }
            "BAND" => {
                let (view, _) = fields.view();
                let band = fields.rect();
                let hidden = fields.hidden();
                let (kinds, bounds) = fields.objects();
                let objects = Objects {
                    kinds: &kinds,
                    bounds: &bounds,
                    hidden: &hidden,
                };
                println!("BAND {}", list(&band_hits(view, band, objects)));
            }
            "HANDLE" => {
                let selection = selection_rect(fields.rect());
                let at = Point::new(fields.float(), fields.float());
                match handle_at(&selection, at) {
                    Some(handle) => {
                        let (hx, hy) = handle.direction();
                        println!("HANDLE {hx} {hy}");
                    }
                    None => println!("HANDLE NONE"),
                }
            }
            "DRAG" => {
                let drag = Point::new(fields.float(), fields.float());
                let moved = drag_offset(drag, shift(fields.int()));
                println!("DRAG {} {}", f(moved.x), f(moved.y));
            }
            "RESIZE" => {
                let direction = (fields.int() as i8, fields.int() as i8);
                let handle = Handle::ALL
                    .into_iter()
                    .find(|handle| handle.direction() == direction)
                    .expect("a handle direction");
                let rect = fields.rect();
                let drag = Point::new(fields.float(), fields.float());
                let modifiers = shift(fields.int());
                let (view, _) = fields.view();
                let scale = resize_scale(handle, &rect, drag, modifiers);
                let matrix = match resize_matrix(view, scale) {
                    Some(m) => format!(
                        "{} {} {} {} {} {}",
                        f(m.a),
                        f(m.b),
                        f(m.c),
                        f(m.d),
                        f(m.e),
                        f(m.f)
                    ),
                    None => "SINGULAR".to_owned(),
                };
                println!(
                    "RESIZE {} {} {} {} {} {}",
                    f(scale.sx),
                    f(scale.sy),
                    f(scale.anchor.x),
                    f(scale.anchor.y),
                    rect_text(&resized_rect(&rect, scale)),
                    matrix
                );
            }
            _ => {}
        }
    }
}
