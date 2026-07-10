//! Desktop notifications for fresh headlines via the standard
//! `org.freedesktop.Notifications` interface (served by Lumen's own
//! notification daemon when it is running).

use std::collections::HashMap;

use tracing::debug;
use zbus::{proxy, zvariant::Value};

use crate::types::NewsItem;

const APP_NAME: &str = "Breaking News";
const APP_ICON: &str = "ld-newspaper-symbolic";

#[proxy(
    interface = "org.freedesktop.Notifications",
    default_service = "org.freedesktop.Notifications",
    default_path = "/org/freedesktop/Notifications"
)]
trait Notifications {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: &str,
        replaces_id: u32,
        app_icon: &str,
        summary: &str,
        body: &str,
        actions: Vec<&str>,
        hints: HashMap<&str, Value<'_>>,
        expire_timeout: i32,
    ) -> zbus::Result<u32>;
}

pub(crate) async fn send(connection: &zbus::Connection, item: &NewsItem) -> zbus::Result<()> {
    let notifications = NotificationsProxy::new(connection).await?;

    let body = match &item.source {
        Some(source) => format!("{source} · {}", item.topic.label()),
        None => item.topic.label().to_owned(),
    };

    let mut hints: HashMap<&str, Value<'_>> = HashMap::new();
    hints.insert("category", Value::from("news"));

    let id = notifications
        .notify(APP_NAME, 0, APP_ICON, &item.title, &body, Vec::new(), hints, -1)
        .await?;

    debug!(id, title = %item.title, "breaking news notification sent");
    Ok(())
}
