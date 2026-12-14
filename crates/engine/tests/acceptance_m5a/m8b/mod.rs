//! MQTT and SOAP acceptance of the engine, black-box through the public API
//! (`sendrook_model`, `sendrook_http::stream_connect`, `Engine`, `sendrook_soap`) against
//! `sendrook_engine::fixture::{mqtt, soap}` and the `mqtt-soap-api` workspace of
//! `support.rs`.
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m8b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.a–h | `model::ac01_*` |
//! | AC-02.a–g | `format::ac02_*` |
//! | AC-03.a–d | `kinds::ac03_*` (AC-03.e–g: UI; AC-03.h manual) |
//! | AC-05.a–j | `mqtt_transport::ac05_*` |
//! | AC-06.a–i, AC-12.f | lib tests of the (crate-private) codec |
//! | AC-07.a–m, AC-08.a–f | `mqtt_connect::ac07_*`, `ac08_*` |
//! | AC-09.a–i, k | `mqtt_transport::ac09_*` (AC-09.j manual) |
//! | AC-10.a–h | `mqtt_subscribe::ac10_*` |
//! | AC-11.a–h | `mqtt_publish::ac11_*` |
//! | AC-12.a–e, g | `mqtt_receive::ac12_*` |
//! | AC-13.a–j | `mqtt_lifecycle::ac13_*` |
//! | AC-14.a–g | `history::ac14_*` |
//! | AC-16.b–e, g | `skip::ac16_*` (AC-16.a, f: `sendrook-cli` `m8b::cli`) |
//! | AC-17.a–j, AC-18.a–g | `soap_wsdl::ac17_*`, `ac18_*` |
//! | AC-19.a–d | `soap_fault::ac19_*` |
//! | AC-20.a–i, k | `soap_engine::ac20_*` (AC-20.j manual) |
//! | AC-21.a–i | `soap_send::ac21_*` (AC-21.h CLI stderr: `sendrook-cli` `m8b::cli`) |
//! | AC-22.a–e, g | `interop::ac22_*` (AC-22.f: `sendrook-import` `m8b::interop`) |

mod format;
mod history;
mod interop;
mod kinds;
mod model;
mod mqtt_connect;
mod mqtt_lifecycle;
mod mqtt_publish;
mod mqtt_receive;
mod mqtt_subscribe;
mod mqtt_transport;
mod skip;
mod soap_engine;
mod soap_fault;
mod soap_send;
mod soap_wsdl;
mod support;
