//! Link the original desktop modules into the Android client.
#[path = "../../../../src/i18n.rs"]
pub mod i18n;
#[path = "../../../../src/links.rs"]
pub mod links;
#[path = "../../../../src/state.rs"]
pub mod state;
#[path = "../../../../src/appearance.rs"]
pub mod appearance;
#[path = "../../../../src/motion.rs"]
pub mod motion;
#[path = "../../../../src/scene.rs"]
pub mod scene;
#[path = "../../../../src/wallpaper.rs"]
pub mod wallpaper;
#[path = "../../../../src/surprises.rs"]
pub mod surprises;
#[path = "../../../../src/hello_paths.rs"]
pub mod hello_paths;
pub mod customize {
    use serde::{Serialize,Deserialize};
    include!("../../../../src/home_prefs.rs");
}
pub mod identity {
    use rust_glass::prelude::*;
    use std::f32::consts::TAU;
    include!("../../../../src/identity_art.rs");
}
pub mod widgets {
    use rust_glass::Painter;
    use rust_glass::{prelude::*,text::TextLayout};
    use std::rc::Rc;
    include!("../../../../src/typography.rs");
    include!("../../../../src/server_flags.rs");
}
pub mod subscription {
    use crate::i18n::{self, tr};
    use crate::state::{Server, ServerKind, Transport};
    use base64::{Engine as _, engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD}};
    use serde_json::Value;
    include!("../../../../src/subscription_parse.rs");
}
#[path = "../../../../src/config.rs"]
pub mod config;
