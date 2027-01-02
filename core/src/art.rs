//! Pictures are named by item, type and tag. The screens never see the server's address.
use crate::types::Images;
use serde_json::Value;

const TYPES: [&str; 4] = ["Primary", "Backdrop", "Logo", "Thumb"];

fn name(id: Option<&str>, kind: &str, tag: Option<&str>) -> Option<String> {
    Some(format!("{}/{kind}/{}", id?, tag?))
}

/// Turns a picture's name into the matching Jellyfin path, or None when it isn't one of ours.
pub fn path(name: &str, width: u32, format: &str) -> Option<String> {
    let mut parts = name.split('/');
    let (id, kind, tag) = (parts.next()?, parts.next()?, parts.next()?);
    let plain = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if parts.next().is_some() || !plain(id) || !plain(tag) || !TYPES.contains(&kind) {
        return None;
    }
    let width = if width > 0 { format!("&maxWidth={}", width.min(3840)) } else { String::new() };
    Some(format!("/Items/{id}/Images/{kind}?tag={tag}&quality=90&format={format}{width}"))
}

pub fn person(id: &str, tag: Option<&str>) -> Option<String> {
    name(Some(id), "Primary", tag)
}

/// Episodes borrow the show's poster, logo and backdrop.
pub fn images_for(item: &Value) -> Images {
    let text = |key: &str| item[key].as_str();
    let own = |key: &str| item["ImageTags"][key].as_str();
    let id = text("Id");
    let episode = text("Type") == Some("Episode");
    Images {
        poster: if episode { name(text("SeriesId"), "Primary", text("SeriesPrimaryImageTag")) } else { name(id, "Primary", own("Primary")) },
        backdrop: name(id, "Backdrop", item["BackdropImageTags"][0].as_str())
            .or_else(|| name(text("ParentBackdropItemId"), "Backdrop", item["ParentBackdropImageTags"][0].as_str())),
        logo: name(id, "Logo", own("Logo")).or_else(|| name(text("ParentLogoItemId"), "Logo", text("ParentLogoImageTag"))),
        still: episode
            .then(|| name(id, "Primary", own("Primary")))
            .flatten()
            .or_else(|| name(id, "Thumb", own("Thumb")))
            .or_else(|| name(text("ParentThumbItemId"), "Thumb", text("ParentThumbImageTag"))),
    }
}
