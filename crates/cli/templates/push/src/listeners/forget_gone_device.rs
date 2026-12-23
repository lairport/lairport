use lairport::push::DeviceGone;
use laravel::event::{Event, listener};

use crate::models::Device;

/// Firebase or Apple said this phone's token no longer works, so it gets no more push.
#[listener]
pub async fn forget_gone_device(event: Event<DeviceGone>) -> laravel::Result<()> {
    Device::query()
        .filter(Device::token.eq(&event.device.token))
        .delete()
        .await?;
    Ok(())
}
