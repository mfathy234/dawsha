//! Turning an image's bytes into pixels, away from the window.

use super::term_tools::TermMsg;
use super::Msg;
use crate::term_state::Picture;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Picture as Sent;
use iced::Task;

/// Decodes an image away from the window's thread.
pub(super) fn decode(session: SessionId, id: u32, picture: Sent) -> Task<Msg> {
    crate::work::perform(
        async move {
            // One at a time, so a burst of images costs one image's memory.
            static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
            tokio::task::spawn_blocking(move || {
                let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
                pixels(&picture)
            })
            .await
            .ok()
            .flatten()
        },
        move |decoded| Msg::Term(TermMsg::Decoded(session, id, decoded)),
    )
}

/// The image as pixels at the size it is drawn, never larger than the data declared and the limits allow.
pub fn pixels(picture: &Sent) -> Option<Decoded> {
    use dawsha_terminal::images::{decode_sixel, PIXEL_LIMIT, SIDE_LIMIT};
    let (width, height) = (u32::from(picture.width), u32::from(picture.height));
    if width == 0
        || height == 0
        || width > SIDE_LIMIT
        || height > SIDE_LIMIT
        || u64::from(width) * u64::from(height) > PIXEL_LIMIT
    {
        return None;
    }
    let image = if picture.sixel {
        let (w, h, rgba) = decode_sixel(&picture.data)?;
        image::RgbaImage::from_raw(w, h, rgba)?
    } else {
        let mut reader = image::ImageReader::new(std::io::Cursor::new(picture.data.as_slice()))
            .with_guessed_format()
            .ok()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(SIDE_LIMIT);
        limits.max_image_height = Some(SIDE_LIMIT);
        limits.max_alloc = Some(PIXEL_LIMIT * 8);
        reader.limits(limits);
        reader.decode().ok()?.into_rgba8()
    };
    if u64::from(image.width()) * u64::from(image.height()) > PIXEL_LIMIT {
        return None;
    }
    let image = if image.dimensions() == (width, height) {
        image
    } else {
        image::imageops::resize(&image, width, height, image::imageops::FilterType::Triangle)
    };
    Some(Decoded {
        width,
        height,
        rgba: image.into_raw().into(),
    })
}

#[derive(Debug, Clone)]
pub struct Decoded {
    width: u32,
    height: u32,
    rgba: bytes::Bytes,
}

impl Decoded {
    pub fn picture(self, id: u32) -> Picture {
        Picture {
            id,
            width: self.width,
            height: self.height,
            bytes: self.rgba.len(),
            handle: iced::widget::image::Handle::from_rgba(self.width, self.height, self.rgba),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::pixels;
    use dawsha_core::message::Picture;

    #[test]
    fn hostile_image_data_gives_nothing() {
        for data in [
            &b"\x89PNG\r\n\x1a\nrubbish"[..],
            b"",
            b"GIF89a\xff\xff\xff\xff",
        ] {
            for sixel in [true, false] {
                let picture = Picture {
                    sixel,
                    width: 4096,
                    height: 4096,
                    data: std::sync::Arc::new(data.to_vec()),
                };
                assert!(pixels(&picture).is_none());
            }
        }
    }
}
