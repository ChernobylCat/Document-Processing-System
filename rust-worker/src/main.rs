//! DocuStream Worker - Main Entry Point
//!
//! Connects to Redis queue, processes PDF jobs, and uploads results to MinIO.

use anyhow::Result;
use clap::Parser;
use tracing::{info, error, Level};
use tracing_subscriber::FmtSubscriber;

use docustream_worker::{
    queue::JobConsumer,
    storage::StorageClient,
    extraction::LayoutAnalyzer,
    chunking::SemanticChunker,
    security::SecurityScanner,
    output::MarkdownRenderer,
};

#[derive(Parser, Debug)]
#[command(name = "docustream-worker")]
#[command(about = "High-performance PDF extraction worker")]
struct Args {
    /// Redis connection URL
    #[arg(long, env = "REDIS_URL", default_value = "redis://localhost:6379")]
    redis_url: String,

    /// MinIO endpoint URL
    #[arg(long, env = "MINIO_ENDPOINT", default_value = "http://localhost:9000")]
    minio_endpoint: String,

    /// MinIO access key
    #[arg(long, env = "MINIO_ACCESS_KEY")]
    minio_access_key: String,

    /// MinIO secret key
    #[arg(long, env = "MINIO_SECRET_KEY")]
    minio_secret_key: String,

    /// Input bucket name
    #[arg(long, env = "INPUT_BUCKET", default_value = "docustream-input")]
    input_bucket: String,

    /// Output bucket name
    #[arg(long, env = "OUTPUT_BUCKET", default_value = "docustream-output")]
    output_bucket: String,

    /// Number of concurrent workers
    #[arg(long, env = "WORKER_COUNT", default_value = "4")]
    worker_count: usize,

    /// Maximum file size in bytes (default 1GB)
    #[arg(long, env = "MAX_FILE_SIZE", default_value = "1073741824")]
    max_file_size: usize,

    /// Maximum pages per document
    #[arg(long, env = "MAX_PAGES", default_value = "10000")]
    max_pages: u32,
}

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize logging
    let subscriber = FmtSubscriber::builder()
        .with_max_level(Level::INFO)
        .with_target(false)
        .compact()
        .init();

    let args = Args::parse();
    
    info!(
        "Starting DocuStream Worker with {} concurrent workers",
        args.worker_count
    );

    // Initialize components
    let storage = StorageClient::new(
        &args.minio_endpoint,
        &args.minio_access_key,
        &args.minio_secret_key,
        &args.input_bucket,
        &args.output_bucket,
    ).await?;

    let scanner = SecurityScanner::new(
        args.max_file_size,
        args.max_pages,
        1000, // max objects
    );

    let analyzer = LayoutAnalyzer::default();
    let chunker = SemanticChunker::new(512, 50); // 512 tokens max, 50 overlap
    let renderer = MarkdownRenderer::new();

    let consumer = JobConsumer::new(
        &args.redis_url,
        storage,
        scanner,
        analyzer,
        chunker,
        renderer,
    ).await?;

    // Start worker pool
    info!("Worker pool initialized, waiting for jobs...");
    consumer.run(args.worker_count).await?;

    Ok(())
}
