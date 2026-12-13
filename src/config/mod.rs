mod io;
mod schema;

#[cfg(test)]
mod tests;

pub use schema::{
    AudioConfig, AudioConfigUpdate, Config, ConfigUpdatePayload, ContextMenuConfig,
    ContextMenuConfigUpdate, DocumentConfig, DocumentConfigUpdate, GeneralConfig,
    GeneralConfigUpdate, ImageConfig, ImageConfigUpdate, PDF_DPI_MAX, PDF_DPI_MIN, ProfileConfig,
    VideoConfig, VideoConfigUpdate, validate_bitrate, validate_custom_profile, validate_pdf_dpi,
};
