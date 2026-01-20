//! Storage client for MinIO/S3
//!
//! Handles file downloads and result uploads.

use anyhow::{Context, Result};
use aws_sdk_s3::{Client, primitives::ByteStream};
use aws_config::Region;

/// Storage client for object storage operations
pub struct StorageClient {
    client: Client,
    input_bucket: String,
    output_bucket: String,
}

impl StorageClient {
    /// Create new storage client
    pub async fn new(
        endpoint: &str,
        access_key: &str,
        secret_key: &str,
        input_bucket: &str,
        output_bucket: &str,
    ) -> Result<Self> {
        let creds = aws_sdk_s3::config::Credentials::new(
            access_key,
            secret_key,
            None,
            None,
            "static",
        );

        let config = aws_sdk_s3::Config::builder()
            .behavior_version_latest()
            .region(Region::new("us-east-1"))
            .endpoint_url(endpoint)
            .credentials_provider(creds)
            .force_path_style(true)
            .build();

        let client = Client::from_conf(config);

        Ok(Self {
            client,
            input_bucket: input_bucket.to_string(),
            output_bucket: output_bucket.to_string(),
        })
    }

    /// Download file from input bucket
    pub async fn download(&self, key: &str) -> Result<Vec<u8>> {
        let response = self.client
            .get_object()
            .bucket(&self.input_bucket)
            .key(key)
            .send()
            .await
            .context("Failed to download from S3")?;

        let data = response.body.collect().await?;
        Ok(data.into_bytes().to_vec())
    }

    /// Upload result to output bucket
    pub async fn upload(&self, key: &str, data: Vec<u8>, content_type: &str) -> Result<String> {
        let body = ByteStream::from(data);

        self.client
            .put_object()
            .bucket(&self.output_bucket)
            .key(key)
            .body(body)
            .content_type(content_type)
            .send()
            .await
            .context("Failed to upload to S3")?;

        Ok(format!("s3://{}/{}", self.output_bucket, key))
    }

    /// Generate presigned URL for download
    pub async fn presign_download(&self, key: &str, expires_in_secs: u64) -> Result<String> {
        use aws_sdk_s3::presigning::PresigningConfig;
        use std::time::Duration;

        let presign_config = PresigningConfig::builder()
            .expires_in(Duration::from_secs(expires_in_secs))
            .build()?;

        let presigned = self.client
            .get_object()
            .bucket(&self.output_bucket)
            .key(key)
            .presigned(presign_config)
            .await?;

        Ok(presigned.uri().to_string())
    }
}
