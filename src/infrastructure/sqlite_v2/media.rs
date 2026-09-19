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
    let filename = path
        .file_name()
        .and_then(|value| value.to_str())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| RepositoryError::UnsupportedImageFormat {
            path: path.to_path_buf(),
            format: "path has no UTF-8 file name".into(),
        })?;

    Ok(Media {
        id: uuid::Uuid::new_v4(),
        filename: filename.into(),
        mime_type: mime_type.into(),
        bytes,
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
