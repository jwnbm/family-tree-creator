use std::path::Path;

use crate::{application::RepositoryError, domain::Media};

/// Reads, validates, and embeds an image without retaining any source-file dependency.
pub fn import_media(path: &Path) -> Result<Media, RepositoryError> {
    let bytes = std::fs::read(path).map_err(|source| RepositoryError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    image::load_from_memory(&bytes).map_err(|source| RepositoryError::Image {
        path: path.to_path_buf(),
        source,
    })?;
    let format = image::guess_format(&bytes).map_err(|source| RepositoryError::Image {
        path: path.to_path_buf(),
        source,
    })?;
    let mime_type = mime_type(format).ok_or_else(|| RepositoryError::UnsupportedImageFormat {
        path: path.to_path_buf(),
        format: format!("{format:?}"),
    })?;
    let filename = original_filename(path)?;

    Ok(Media {
        id: uuid::Uuid::new_v4(),
        filename: filename.into(),
        mime_type: mime_type.into(),
        bytes: bytes.into(),
    })
}

fn mime_type(format: image::ImageFormat) -> Option<&'static str> {
    use image::ImageFormat;

    Some(match format {
        ImageFormat::Avif => "image/avif",
        ImageFormat::Bmp => "image/bmp",
        ImageFormat::Dds => "image/vnd-ms.dds",
        ImageFormat::Farbfeld => "image/x-farbfeld",
        ImageFormat::Gif => "image/gif",
        ImageFormat::Hdr => "image/vnd.radiance",
        ImageFormat::Ico => "image/x-icon",
        ImageFormat::Jpeg => "image/jpeg",
        ImageFormat::OpenExr => "image/x-exr",
        ImageFormat::Png => "image/png",
        ImageFormat::Pnm => "image/x-portable-anymap",
        ImageFormat::Qoi => "image/qoi",
        ImageFormat::Tga => "image/x-tga",
        ImageFormat::Tiff => "image/tiff",
        ImageFormat::WebP => "image/webp",
        _ => return None,
    })
}

fn original_filename(path: &Path) -> Result<&str, RepositoryError> {
    path.file_name()
        .and_then(|value| value.to_str())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| RepositoryError::InvalidMediaFilename {
            path: path.to_path_buf(),
        })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::original_filename;
    #[cfg(unix)]
    use crate::application::RepositoryError;

    #[cfg(unix)]
    #[test]
    fn original_filename_reports_non_utf8_names_with_a_specific_error() {
        use std::os::unix::ffi::OsStringExt;

        let path = PathBuf::from(std::ffi::OsString::from_vec(vec![
            0xff, b'.', b'p', b'n', b'g',
        ]));
        let error = original_filename(&path).unwrap_err();

        assert!(matches!(
            error,
            RepositoryError::InvalidMediaFilename { path: error_path } if error_path == path
        ));
    }

    #[cfg(not(unix))]
    #[test]
    fn original_filename_preserves_a_unicode_name() {
        let path = PathBuf::from("写真.png");

        assert_eq!(original_filename(&path).unwrap(), "写真.png");
    }
}
