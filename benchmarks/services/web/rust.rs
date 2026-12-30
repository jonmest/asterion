use std::error::Error;

use askama::Template;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use deadpool_postgres::tokio_postgres::{NoTls, Row};
use deadpool_postgres::{Config, Object, Pool, PoolConfig, Runtime};
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
struct Greeting {
    message: &'static str,
}

#[derive(Serialize)]
struct World {
    id: i64,
    number: i64,
}

struct Fortune {
    id: i64,
    message: String,
}

#[derive(Template)]
#[template(
    ext = "html",
    source = "<!DOCTYPE html><html><head><title>Fortunes</title></head><body><table><tr><th>id</th><th>message</th></tr>\
{% for fortune in fortunes %}<tr><td>{{ fortune.id }}</td><td>{{ fortune.message }}</td></tr>{% endfor %}</table></body></html>"
)]
struct Page {
    fortunes: Vec<Fortune>,
}

/// Every failure is a 500.
struct Failure(Box<dyn Error>);

impl<E: Into<Box<dyn Error>>> From<E> for Failure {
    fn from(error: E) -> Self {
        Self(error.into())
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        eprintln!("{}", self.0);
        StatusCode::INTERNAL_SERVER_ERROR.into_response()
    }
}

#[derive(Deserialize)]
struct Wanted {
    #[serde(default)]
    count: i64,
}

fn world_of(row: &Row) -> World {
    World {
        id: row.get(0),
        number: row.get(1),
    }
}

async fn random_world(client: &Object) -> Result<World, Failure> {
    let find = client
        .prepare_cached("select id, number from worlds where id = $1")
        .await?;
    let row = client
        .query_one(&find, &[&rand::random_range(1..=10000i64)])
        .await?;
    Ok(world_of(&row))
}

async fn one(State(pool): State<Pool>) -> Result<Json<World>, Failure> {
    Ok(Json(random_world(&pool.get().await?).await?))
}

async fn many(
    State(pool): State<Pool>,
    Query(wanted): Query<Wanted>,
) -> Result<Json<Vec<World>>, Failure> {
    let client = pool.get().await?;
    let mut worlds = Vec::new();
    for _ in 0..wanted.count.clamp(1, 100) {
        worlds.push(random_world(&client).await?);
    }
    Ok(Json(worlds))
}

async fn changed(
    State(pool): State<Pool>,
    Query(wanted): Query<Wanted>,
) -> Result<Json<Vec<World>>, Failure> {
    let client = pool.get().await?;
    let change = client
        .prepare_cached("update worlds set number = $1 where id = $2")
        .await?;
    let mut worlds = Vec::new();
    for _ in 0..wanted.count.clamp(1, 100) {
        let mut world = random_world(&client).await?;
        world.number = rand::random_range(1..=10000);
        client.execute(&change, &[&world.number, &world.id]).await?;
        worlds.push(world);
    }
    Ok(Json(worlds))
}

async fn page(State(pool): State<Pool>) -> Result<Html<String>, Failure> {
    let client = pool.get().await?;
    let all = client
        .prepare_cached("select id, message from fortunes")
        .await?;
    let rows = client.query(&all, &[]).await?;
    let mut fortunes: Vec<Fortune> = rows
        .iter()
        .map(|row| Fortune {
            id: row.get(0),
            message: row.get(1),
        })
        .collect();
    fortunes.push(Fortune {
        id: 0,
        message: "Added while the page was asked for".to_owned(),
    });
    fortunes.sort_by(|one, other| one.message.cmp(&other.message));
    Ok(Html(Page { fortunes }.render()?))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let port = std::env::args().nth(1).ok_or("which port?")?;
    let config = Config {
        url: Some(std::env::var("DATABASE_URL")?),
        pool: Some(PoolConfig::new(16)),
        ..Config::default()
    };
    let pool = config.create_pool(Some(Runtime::Tokio1), NoTls)?;
    let routes = Router::new()
        .route("/text", get(async || "Hello, World!"))
        .route(
            "/json",
            get(async || {
                Json(Greeting {
                    message: "Hello, World!",
                })
            }),
        )
        .route("/one", get(one))
        .route("/many", get(many))
        .route("/page", get(page))
        .route("/changed", get(changed))
        .with_state(pool);
    let listener = tokio::net::TcpListener::bind(format!("127.0.0.1:{port}")).await?;
    axum::serve(listener, routes).await?;
    Ok(())
}
