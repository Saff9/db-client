mod routes;
mod state;
mod storage;

use axum::{
    routing::{delete, get, post, put},
    Router,
};
use std::net::SocketAddr;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "qf_server=info,qf_drivers=info,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let state = state::AppState::new()?;
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let api = Router::new()
        .route("/health", get(routes::health))
        .route("/workspace", get(routes::workspace_info))
        .route(
            "/connections",
            get(routes::list_connections).post(routes::upsert_connection),
        )
        .route(
            "/connections/:id",
            get(routes::get_connection).put(routes::update_connection),
        )
        .route("/connections/:id/delete", post(routes::delete_connection))
        .route("/connections/test", post(routes::test_connection))
        .route("/connect", post(routes::connect))
        .route("/disconnect", post(routes::disconnect))
        .route("/sessions", get(routes::list_sessions))
        .route("/query", post(routes::run_query))
        .route("/schemas", post(routes::list_schemas))
        .route("/tables", post(routes::list_tables))
        .route("/describe", post(routes::describe_table))
        .route("/preview", post(routes::preview_table))
        .route("/history", get(routes::list_history))
        .route("/history/clear", post(routes::clear_history))
        .route("/export", post(routes::export_query))
        .route("/import", post(routes::import_data));

    let app = Router::new()
        .nest("/api", api)
        .fallback(get(routes::static_handler))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8787);
    let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let addr: SocketAddr = format!("{}:{}", host, port)
        .parse()
        .unwrap_or_else(|_| SocketAddr::from(([127, 0, 0, 1], port)));
    tracing::info!("QueryForge server listening on http://{}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
