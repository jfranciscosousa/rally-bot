use axum::{Router, http::header, response::Html, routing::get};
use serenity::all::{ApplicationId, Permissions};

const PAGE: &str = include_str!("homepage.html");
const FAVICON: &str = include_str!("favicon.svg");
pub const BOT_PERMISSIONS: Permissions = Permissions::VIEW_CHANNEL
    .union(Permissions::SEND_MESSAGES)
    .union(Permissions::EMBED_LINKS)
    .union(Permissions::ATTACH_FILES)
    .union(Permissions::CREATE_PUBLIC_THREADS)
    .union(Permissions::SEND_MESSAGES_IN_THREADS)
    .union(Permissions::MANAGE_THREADS);

pub fn router(application_id: ApplicationId) -> Router {
    Router::new()
        .route("/", get(move || async move { page(application_id) }))
        .route(
            "/favicon.svg",
            get(|| async { ([(header::CONTENT_TYPE, "image/svg+xml")], FAVICON) }),
        )
}

fn page(application_id: ApplicationId) -> Html<String> {
    let invite_url = format!(
        "https://discord.com/oauth2/authorize?client_id={application_id}&amp;integration_type=0&amp;scope=bot%20applications.commands&amp;permissions={}",
        BOT_PERMISSIONS.bits(),
    );
    Html(PAGE.replace("{{INVITE_URL}}", &invite_url))
}
