mod io;
mod schema;

#[cfg(test)]
mod tests;

pub use schema::{
    AudioConfig, AudioConfigUpdate, Config, ConfigUpdatePayload, ContextMenuConfig,
    ContextMenuConfigUpdate, DocumentConfig, DocumentConfigUpdate, GeneralConfig,
    GeneralConfigUpdate, ImageConfig, ImageConfigUpdate, ProfileConfig, VideoConfig,
    VideoConfigUpdate, validate_custom_profile,
};
