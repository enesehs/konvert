mod office;
mod pdf;
mod subtitle;
#[cfg(test)]
mod tests;

#[cfg(test)]
use office::{
    acquire_soffice_lock, build_soffice_pdf_command, encode_file_uri,
    extract_docx_text_with_budget, read_limited_xml, reset_soffice_lock_poison, unescape_xml,
};
pub use office::{
    convert_docx, convert_docx_with_policy, convert_to_pdf_via_soffice, convert_udf,
    convert_udf_with_policy, extract_text_from_xml, write_html_document,
};
pub use pdf::{
    LargerThanInputError, compress_pdf, compress_pdf_to_size, compress_pdf_to_size_with_policy,
    compress_pdf_with_options, compress_pdf_with_options_and_policy, convert_pdf_to_images,
    convert_pdf_to_images_with_policy, reorder_pdf_pages, reorder_pdf_pages_with_policy,
    split_pdf_pages, split_pdf_pages_with_policy, validate_pdf_page_spec,
};
#[cfg(test)]
use pdf::{
    build_ghostscript_pdf_command, build_pdftoppm_command, commit_staged_dir,
    compress_pdf_to_size_with_runner, compress_pdf_with_runner, dir_has_files,
    reorder_pdf_pages_with_runner, split_pdf_pages_with_tools,
};
#[cfg(test)]
use subtitle::strip_subtitle_markup;
pub use subtitle::{convert_subtitle, convert_subtitle_with_policy};

pub(super) use crate::converter::{TempDirGuard, TempFileGuard};
use std::sync::atomic::AtomicUsize;

pub(super) static TEMP_DOC_COUNTER: AtomicUsize = AtomicUsize::new(0);
