mod office;
mod pdf;
mod subtitle;
#[cfg(test)]
mod tests;

#[cfg(test)]
use office::{
    build_soffice_pdf_command, encode_file_uri, extract_docx_text_with_budget, read_limited_xml,
    unescape_xml,
};
pub use office::{
    convert_docx, convert_to_pdf_via_soffice, convert_udf, extract_text_from_xml,
    write_html_document,
};
pub use pdf::{
    LargerThanInputError, compress_pdf, compress_pdf_to_size, compress_pdf_with_options,
    convert_pdf_to_images, reorder_pdf_pages, split_pdf_pages, validate_pdf_page_spec,
};
#[cfg(test)]
use pdf::{
    build_ghostscript_pdf_command, build_pdftoppm_command, commit_staged_dir,
    compress_pdf_to_size_with_runner, compress_pdf_with_runner, dir_has_files,
    reorder_pdf_pages_with_runner, split_pdf_pages_with_tools,
};
pub use subtitle::convert_subtitle;
#[cfg(test)]
use subtitle::strip_subtitle_markup;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;

pub(super) static TEMP_DOC_COUNTER: AtomicUsize = AtomicUsize::new(0);

pub(super) struct TempDirGuard(pub(super) PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(super) struct TempFileGuard(pub(super) PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
