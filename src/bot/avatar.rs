use std::sync::Arc;

use image::RgbaImage;
use teloxide::prelude::*;

use crate::bot::telegram::download_file_bytes;
use crate::bot::{AppBot, AppState};
use crate::render::assets::{AVATAR_CACHE_MAX_EDGE, CachedImageLookup};

pub(crate) async fn fetch_user_avatar(
    bot: &AppBot,
    state: &AppState,
    user_id: i64,
) -> Option<Arc<RgbaImage>> {
    let key = user_id.to_string();
    match state
        .assets
        .lookup_cached_image("avatars", &key, Some(AVATAR_CACHE_MAX_EDGE))
        .await
    {
        CachedImageLookup::Hit(img) => return Some(img),
        CachedImageLookup::NegativeHit => return None,
        CachedImageLookup::Miss => {}
    }

    let uid = u64::try_from(user_id).ok()?;
    let Ok(photos) = bot
        .get_user_profile_photos(UserId(uid))
        .limit(1)
        .await
        .inspect_err(|err| state.metrics.record_telegram_error(err))
    else {
        return None;
    };
    let Some(sizes) = photos.photos.first() else {
        // User has no profile photo: negative-cache in RAM so we skip repeated Telegram calls
        state.assets.put_negative_ram("avatars", &key).await;
        return None;
    };
    let Some(chosen) = sizes
        .iter()
        .find(|p| p.width >= 160)
        .or_else(|| sizes.last())
    else {
        state.assets.put_negative_ram("avatars", &key).await;
        return None;
    };
    let bytes = download_file_bytes(bot, &state.metrics, &chosen.file.id.0).await?;
    state
        .assets
        .put_cached_raw_image("avatars", &key, bytes, Some(AVATAR_CACHE_MAX_EDGE))
        .await
}
