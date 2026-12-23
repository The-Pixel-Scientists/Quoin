// SPDX-License-Identifier: AGPL-3.0-or-later
//! Printing the pages (issue #208). The page sets them out one to a sheet,
//! with no margins of its own; this says how large a sheet is, where a web
//! view does not take that from the page, and opens the system's dialog.

use tauri::{Runtime, WebviewWindow};

/// The largest side of a sheet, in points: that of the largest PDF page.
const LARGEST: f64 = 14_400.0;

/// Opens the print dialog on what the page has set out, on sheets of
/// `width` by `height` points.
#[tauri::command]
pub fn print_pages<R: Runtime>(
    window: WebviewWindow<R>,
    width: f64,
    height: f64,
) -> Result<(), String> {
    if ![width, height].iter().all(|s| (1.0..=LARGEST).contains(s)) {
        return Err("Those pages are of a size that cannot be printed.".into());
    }
    open(&window, width, height).map_err(|e| e.to_string())
}

/// WebView2 takes the size from the page.
#[cfg(windows)]
fn open<R: Runtime>(window: &WebviewWindow<R>, _: f64, _: f64) -> tauri::Result<()> {
    window.print()
}

#[cfg(target_os = "macos")]
fn open<R: Runtime>(window: &WebviewWindow<R>, width: f64, height: f64) -> tauri::Result<()> {
    use objc2_app_kit::NSPrintInfo;
    use objc2_foundation::NSSize;

    let printing = window.clone();
    window.run_on_main_thread(move || {
        // The one the dialog starts from.
        NSPrintInfo::sharedPrintInfo().setPaperSize(NSSize::new(width, height));
        if let Err(e) = printing.print() {
            eprintln!("quoin: could not print: {e}");
        }
    })
}

#[cfg(target_os = "linux")]
fn open<R: Runtime>(window: &WebviewWindow<R>, width: f64, height: f64) -> tauri::Result<()> {
    use gtk::prelude::*;
    use webkit2gtk::{PrintOperation, PrintOperationExt};

    window.with_webview(move |web| {
        let web = web.inner();
        let setup = gtk::PageSetup::new();
        setup.set_paper_size(&paper(width, height));
        setup.set_orientation(if width > height {
            gtk::PageOrientation::Landscape
        } else {
            gtk::PageOrientation::Portrait
        });
        setup.set_top_margin(0.0, gtk::Unit::Points);
        setup.set_right_margin(0.0, gtk::Unit::Points);
        setup.set_bottom_margin(0.0, gtk::Unit::Points);
        setup.set_left_margin(0.0, gtk::Unit::Points);
        let print = PrintOperation::new(&web);
        print.set_page_setup(&setup);
        let over = web
            .toplevel()
            .and_then(|w| w.downcast::<gtk::Window>().ok());
        print.run_dialog(over.as_ref());
    })
}

/// The paper of that size, upright: one that printers know by name, such as
/// A4, where there is one.
#[cfg(target_os = "linux")]
fn paper(width: f64, height: f64) -> gtk::PaperSize {
    let (short, long) = (width.min(height), width.max(height));
    let close = |a: f64, b: f64| (a - b).abs() < 1.5;
    gtk::PaperSize::paper_sizes(false)
        .into_iter()
        .find(|p| {
            close(p.width(gtk::Unit::Points), short) && close(p.height(gtk::Unit::Points), long)
        })
        .unwrap_or_else(|| {
            gtk::PaperSize::new_custom("quoin", "As the pages", short, long, gtk::Unit::Points)
        })
}
