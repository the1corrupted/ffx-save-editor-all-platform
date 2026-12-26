//! Tests of `ffx-gui/src/misc_tab.rs`.

use super::*;
use crate::tests::write::{frame, frame_with_shapes, Folder};
use crate::tests::fixtures;
use crate::{App, Tab};
use eframe::egui::{Event, Shape};

/// Everything drawn while the pointer is on a checkbox.
fn pointing_at(label: &str) -> String {
    let folder = Folder::new(&format!("owner-{label}"), &[("ffx_012", fixtures::LATER)]);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    ctx.style_mut(|s| s.interaction.tooltip_delay = 0.0);
    let mut app = App::empty();
    app.open(&folder.dir.join("ffx_012"));
    (app.tab, app.misc.page) = (Tab::Misc, Page::Commands);
    frame(&ctx, &mut app, vec![]);
    let at = frame(&ctx, &mut app, vec![]).iter().find(|t| t.label == label).unwrap().rect.center();
    frame(&ctx, &mut app, vec![Event::PointerMoved(at)]);
    (0..3).for_each(|_| drop(frame(&ctx, &mut app, vec![])));
    let text = |s: &Shape| if let Shape::Text(t) = s { t.galley.text().to_string() } else { String::new() };
    frame_with_shapes(&ctx, &mut app, vec![]).1.iter().map(|s| text(&s.shape) + "\n").collect()
}

#[test]
fn pointing_at_an_overdrive_names_its_owner() {
    assert!(pointing_at("Banishing Blade").contains("Auron\noffset 15788"));
    assert!(pointing_at("Energy Blast").contains("Valefor\noffset"));
}
