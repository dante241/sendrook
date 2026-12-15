//! Themes and templates acceptance of the engine, black-box through the public API
//! (`sendrook_model` theme/template types, `sendrook_engine::themes`, `Engine` theme and
//! template methods, `sendrook_workspace::templates`, `subscribe_templates`) on machine
//! M, the theme files F1-F8 and workspace W of `support.rs`.
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m11a::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.a–d | `model::ac01_*` |
//! | AC-01.e | `codes::ac01_e_*` |
//! | AC-02.a–c | `parse::ac02_*` |
//! | AC-03.a–c | `parse::ac03_*` |
//! | AC-04.a–d | `parse::ac04_*` |
//! | AC-05.a–d | `themes::ac05_*` |
//! | AC-06.a–f | `themes::ac06_*` |
//! | AC-07.a–d | `themes::ac07_*` |
//! | AC-08.a–d | `themes::ac08_*` |
//! | AC-09.a–b | `themes::ac09_*` |
//! | AC-10.a–c | `themes::ac10_*` |
//! | AC-11.a–g | `templates::ac11_*` |
//! | AC-12.a–c | `templates::ac12_*` |
//! | AC-13.a–e | `templates::ac13_*` |
//! | AC-14.a–c | `templates::ac14_*` |
//! | AC-15.a–d | `templates::ac15_*` |
//! | AC-16.a–c | `templates::ac16_*` |
//! | AC-17.a–e | `watch::ac17_*` |
//! | AC-31.a–b | `demo::ac31_a_b_theme_and_template_demo_flow` |

mod codes;
mod demo;
mod model;
mod parse;
mod support;
mod templates;
mod themes;
mod watch;
