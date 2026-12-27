use std::time::Duration;

use crate::host::{Clock, Keyboard};

const RELEASE_TIMEOUT: Duration = Duration::from_secs(1);
const RELEASE_POLL: Duration = Duration::from_millis(10);

/// Waits until the keys of the shortcut that started this are up, because with them down the app
/// gets another shortcut instead. Whoever keeps holding them gets the keys anyway.
pub(crate) fn wait_for_release(host: &(impl Keyboard + Clock)) {
    let deadline = host.now() + RELEASE_TIMEOUT;
    while host.modifiers_held() && host.now() < deadline {
        host.sleep(RELEASE_POLL);
    }
}
