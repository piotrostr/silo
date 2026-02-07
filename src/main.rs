use axum::{
    extract::Json,
    http::{header, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Router,
};
use chrono::{DateTime, Utc};
use colored::Colorize;
use local_ip_address::local_ip;
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::OnceLock;
use tower_http::cors::{Any, CorsLayer};

static SILO_HOST: OnceLock<String> = OnceLock::new();

fn get_host() -> &'static str {
    SILO_HOST.get_or_init(|| {
        std::env::var("SILO_HOST").unwrap_or_else(|_| {
            local_ip()
                .map(|ip| ip.to_string())
                .unwrap_or_else(|_| "localhost".to_string())
        })
    })
}

const INJECT_JS: &str = r#"((u)=>{const n=typeof navigator!=='undefined'&&navigator.product==='ReactNative',w=typeof window!=='undefined'&&(window.ReactNativeWebView||window.parent!==window),s=n?'rn-native':w?'rn-webview':'web';let b=[],t=null;const f=()=>{if(!b.length)return;const e=b;b=[];t=null;fetch(u+'/logs',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(e)}).catch(()=>{})};const p=(l,a)=>{b.push({level:l,source:s,message:a.map(x=>typeof x==='string'?x:JSON.stringify(x)).join(' '),data:a.length>1||typeof a[0]!=='string'?a:undefined,timestamp:new Date().toISOString()});if(!t)t=setTimeout(f,50)};['log','info','warn','error','debug'].forEach(l=>{const o=console[l];console[l]=(...a)=>{o.apply(console,a);p(l,a)}});console.log('[silo]',s)})"#;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum LogLevel {
    Log,
    Info,
    Warn,
    Error,
    Debug,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Source {
    RnNative,
    RnWebview,
    Web,
}

#[derive(Debug, Deserialize)]
struct LogEntry {
    level: LogLevel,
    source: Source,
    message: String,
    #[serde(default)]
    data: Option<serde_json::Value>,
    #[serde(default = "Utc::now")]
    timestamp: DateTime<Utc>,
}

impl LogEntry {
    fn print(&self) {
        let ts = self.timestamp.format("%H:%M:%S%.3f");

        let source_tag = match self.source {
            Source::RnNative => "[RN]".magenta(),
            Source::RnWebview => "[WV]".cyan(),
            Source::Web => "[WEB]".blue(),
        };

        let level_tag = match self.level {
            LogLevel::Log => "LOG".white(),
            LogLevel::Info => "INF".green(),
            LogLevel::Warn => "WRN".yellow(),
            LogLevel::Error => "ERR".red().bold(),
            LogLevel::Debug => "DBG".dimmed(),
        };

        let msg = match self.level {
            LogLevel::Error => self.message.red().to_string(),
            LogLevel::Warn => self.message.yellow().to_string(),
            _ => self.message.clone(),
        };

        print!("{} {} {} {}", ts.to_string().dimmed(), source_tag, level_tag, msg);

        if let Some(data) = &self.data {
            if !data.is_null() {
                let pretty = serde_json::to_string_pretty(data).unwrap_or_default();
                print!(" {}", pretty.dimmed());
            }
        }

        println!();
    }
}

async fn handle_log(Json(entry): Json<LogEntry>) -> StatusCode {
    entry.print();
    StatusCode::OK
}

async fn handle_batch(Json(entries): Json<Vec<LogEntry>>) -> StatusCode {
    for entry in entries {
        entry.print();
    }
    StatusCode::OK
}

async fn serve_js() -> impl IntoResponse {
    let host = get_host();
    let is_deployed = host.contains(".app") || host.contains(".dev") || host.contains(".fly");
    let url = if is_deployed {
        format!("https://{}", host)
    } else {
        let port = std::env::var("PORT").unwrap_or_else(|_| "3033".to_string());
        format!("http://{}:{}", host, port)
    };
    let js = format!("{}('{}')", INJECT_JS, url);
    ([(header::CONTENT_TYPE, "application/javascript")], js)
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let app = Router::new()
        .route("/silo.js", get(serve_js))
        .route("/log", post(handle_log))
        .route("/logs", post(handle_batch))
        .route("/healthz", get(|| async { Json(serde_json::json!({"status": "ok"})) }))
        .layer(cors);

    let port: u16 = std::env::var("PORT")
        .unwrap_or_else(|_| "3033".to_string())
        .parse()
        .unwrap_or(3033);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));

    let host = get_host();
    println!("{}", "silo".bold().green());
    println!("listening on {} ({})", format!("{}:{}", host, port).cyan(), addr);
    println!();
    println!("inject via:");
    println!("  {}", format!("<script src=\"http://{}:{}/silo.js\"></script>", host, port).dimmed());
    println!("  {}", format!("eval(await fetch('http://{}:{}/silo.js').then(r=>r.text()))", host, port).dimmed());
    println!();

    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;

    fn app() -> Router {
        Router::new()
            .route("/log", post(handle_log))
            .route("/logs", post(handle_batch))
    }

    #[tokio::test]
    async fn test_single_log() {
        let body = serde_json::json!({
            "level": "info",
            "source": "rn-native",
            "message": "test message"
        });

        let response = app()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/log")
                    .header("content-type", "application/json")
                    .body(Body::from(serde_json::to_string(&body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn test_batch_logs() {
        let body = serde_json::json!([
            { "level": "log", "source": "web", "message": "first" },
            { "level": "error", "source": "rn-webview", "message": "second" }
        ]);

        let response = app()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/logs")
                    .header("content-type", "application/json")
                    .body(Body::from(serde_json::to_string(&body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }
}
