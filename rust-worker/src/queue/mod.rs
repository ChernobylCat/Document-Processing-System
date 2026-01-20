//! Redis job queue consumer
//!
//! Consumes jobs from Redis and processes them.

use anyhow::{Context, Result};
use redis::{AsyncCommands, aio::ConnectionManager};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use tracing::{info, error, warn};

use crate::models::{ProcessingJob, ProcessingResult, SemanticChunk};
use crate::extraction::{LayoutAnalyzer, PdfParser};
use crate::chunking::SemanticChunker;
use crate::security::SecurityScanner;
use crate::output::MarkdownRenderer;
use crate::storage::StorageClient;

const QUEUE_KEY: &str = "docustream:jobs:pending";
const PROCESSING_KEY: &str = "docustream:jobs:processing";
const RESULTS_KEY: &str = "docustream:jobs:results";

/// Job consumer for processing PDF documents
pub struct JobConsumer {
    redis: ConnectionManager,
    storage: Arc<StorageClient>,
    scanner: Arc<SecurityScanner>,
    analyzer: Arc<LayoutAnalyzer>,
    chunker: Arc<SemanticChunker>,
    renderer: Arc<MarkdownRenderer>,
}

impl JobConsumer {
    /// Create new job consumer
    pub async fn new(
        redis_url: &str,
        storage: StorageClient,
        scanner: SecurityScanner,
        analyzer: LayoutAnalyzer,
        chunker: SemanticChunker,
        renderer: MarkdownRenderer,
    ) -> Result<Self> {
        let client = redis::Client::open(redis_url)
            .context("Failed to connect to Redis")?;
        let redis = ConnectionManager::new(client).await?;

        Ok(Self {
            redis,
            storage: Arc::new(storage),
            scanner: Arc::new(scanner),
            analyzer: Arc::new(analyzer),
            chunker: Arc::new(chunker),
            renderer: Arc::new(renderer),
        })
    }

    /// Run worker pool
    pub async fn run(&self, worker_count: usize) -> Result<()> {
        let semaphore = Arc::new(Semaphore::new(worker_count));

        loop {
            // Acquire permit
            let permit = semaphore.clone().acquire_owned().await?;

            // Try to get a job
            let job = match self.pop_job().await {
                Ok(Some(job)) => job,
                Ok(None) => {
                    drop(permit);
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
                Err(e) => {
                    error!("Failed to pop job: {}", e);
                    drop(permit);
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue;
                }
            };

            // Clone refs for the task
            let storage = self.storage.clone();
            let scanner = self.scanner.clone();
            let analyzer = self.analyzer.clone();
            let chunker = self.chunker.clone();
            let renderer = self.renderer.clone();
            let mut redis = self.redis.clone();

            // Spawn processing task
            tokio::spawn(async move {
                let job_id = job.id.clone();
                info!(job_id = %job_id, "Processing job");

                let result = Self::process_job(
                    &job,
                    &storage,
                    &scanner,
                    &analyzer,
                    &chunker,
                    &renderer,
                ).await;

                // Store result
                match &result {
                    Ok(res) => {
                        info!(
                            job_id = %job_id,
                            pages = res.page_count,
                            chunks = res.chunk_count,
                            time_ms = res.process_time_ms,
                            "Job completed"
                        );
                    }
                    Err(e) => {
                        error!(job_id = %job_id, error = %e, "Job failed");
                    }
                }

                // Update Redis with result
                let result_json = serde_json::to_string(&result.unwrap_or_else(|e| {
                    ProcessingResult {
                        job_id: job_id.clone(),
                        page_count: 0,
                        chunk_count: 0,
                        node_count: 0,
                        output_key: String::new(),
                        process_time_ms: 0,
                        error: Some(e.to_string()),
                    }
                })).unwrap();

                let _: () = redis.hset(RESULTS_KEY, &job_id, &result_json).await.ok().unwrap_or(());
                let _: () = redis.lrem(PROCESSING_KEY, 1, &job_id).await.ok().unwrap_or(());

                // Send webhook if configured
                if let Some(webhook_url) = &job.webhook_url {
                    if let Err(e) = Self::send_webhook(webhook_url, &result_json).await {
                        warn!(job_id = %job_id, error = %e, "Failed to send webhook");
                    }
                }

                drop(permit);
            });
        }
    }

    /// Pop job from queue atomically
    async fn pop_job(&self) -> Result<Option<ProcessingJob>> {
        let mut conn = self.redis.clone();

        // BRPOPLPUSH with timeout
        let result: Option<String> = redis::cmd("BRPOPLPUSH")
            .arg(QUEUE_KEY)
            .arg(PROCESSING_KEY)
            .arg(1) // 1 second timeout
            .query_async(&mut conn)
            .await?;

        match result {
            Some(json) => {
                let job: ProcessingJob = serde_json::from_str(&json)?;
                Ok(Some(job))
            }
            None => Ok(None),
        }
    }

    /// Process a single job
    async fn process_job(
        job: &ProcessingJob,
        storage: &StorageClient,
        scanner: &SecurityScanner,
        analyzer: &LayoutAnalyzer,
        chunker: &SemanticChunker,
        renderer: &MarkdownRenderer,
    ) -> Result<ProcessingResult> {
        let start = Instant::now();

        // 1. Download file
        let pdf_bytes = storage.download(&job.file_key).await?;

        // 2. Security scan
        let scan_result = scanner.scan(&pdf_bytes)
            .map_err(|e| anyhow::anyhow!("Security scan failed: {}", e))?;

        // 3. Parse PDF
        let parser = PdfParser::default();
        let parsed = parser.parse(&pdf_bytes)?;

        // 4. Build layout analyzer with calibration
        let mut local_analyzer = analyzer.clone();
        local_analyzer.calibrate(&parsed.text_elements);

        // 5. Group elements and build tree
        let nodes = local_analyzer.group_elements(parsed.text_elements);
        let doc_tree = local_analyzer.build_tree(nodes);

        // 6. Chunk document
        let chunks = chunker.chunk_document(&doc_tree);

        // 7. Render to Markdown
        let markdown = renderer.render(&doc_tree);

        // 8. Prepare output
        let output = ProcessingOutput {
            job_id: job.id.clone(),
            markdown,
            chunks: chunks.clone(),
            page_count: scan_result.page_count,
        };

        let output_json = serde_json::to_vec_pretty(&output)?;
        let output_key = format!("{}/result.json", job.id);

        // 9. Upload result
        storage.upload(&output_key, output_json, "application/json").await?;

        let elapsed = start.elapsed();

        Ok(ProcessingResult {
            job_id: job.id.clone(),
            page_count: scan_result.page_count,
            chunk_count: chunks.len(),
            node_count: doc_tree.node_count(),
            output_key,
            process_time_ms: elapsed.as_millis() as u64,
            error: None,
        })
    }

    /// Send webhook notification
    async fn send_webhook(url: &str, payload: &str) -> Result<()> {
        let client = reqwest::Client::new();
        client
            .post(url)
            .header("Content-Type", "application/json")
            .body(payload.to_string())
            .timeout(Duration::from_secs(10))
            .send()
            .await?;
        Ok(())
    }
}

/// Output structure stored in S3
#[derive(Debug, serde::Serialize)]
struct ProcessingOutput {
    job_id: String,
    markdown: String,
    chunks: Vec<SemanticChunk>,
    page_count: u32,
}

impl Clone for LayoutAnalyzer {
    fn clone(&self) -> Self {
        LayoutAnalyzer::default()
    }
}
