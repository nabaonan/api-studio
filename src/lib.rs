//! RustAPI Studio: an Apifox-style API workspace.
//!
//! The UI is written with Native Shell (NSH): native views, the platform's
//! text system and NSH's retained-mode reactive graph. One code base runs the
//! same workspace on macOS, Windows, Linux, iOS, Android and the web.

pub mod app;
pub mod codegen;
pub mod exporter;
pub mod http;
pub mod importer;
pub mod mock;
pub mod model;
pub mod proxy;
pub mod seed;
pub mod syntax;
pub mod theme;
pub mod ui;
pub mod update;
pub mod ws;

pub use app::App;

use nsh_core::prelude::*;

/// The app's native UI set: it uses only built-in components, so there is
/// nothing extra to register. Declaring it lets `nsh test` drive the real UI.
#[native_module("rustapi-studio/native")]
fn native(_registry: &mut Registry) {}
