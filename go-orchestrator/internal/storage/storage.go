// Package storage provides MinIO/S3 object storage operations.
package storage

import (
	"context"
	"fmt"
	"io"
	"net/url"
	"time"

	"github.com/minio/minio-go/v7"
	"github.com/minio/minio-go/v7/pkg/credentials"
)

// MinIOClient handles object storage operations
type MinIOClient struct {
	client       *minio.Client
	inputBucket  string
	outputBucket string
}

// NewMinIOClient creates a new MinIO storage client
func NewMinIOClient(
	endpoint, accessKey, secretKey string,
	inputBucket, outputBucket string,
) (*MinIOClient, error) {
	// Parse endpoint to determine if SSL
	useSSL := false
	if len(endpoint) > 8 && endpoint[:8] == "https://" {
		useSSL = true
		endpoint = endpoint[8:]
	} else if len(endpoint) > 7 && endpoint[:7] == "http://" {
		endpoint = endpoint[7:]
	}

	client, err := minio.New(endpoint, &minio.Options{
		Creds:  credentials.NewStaticV4(accessKey, secretKey, ""),
		Secure: useSSL,
	})
	if err != nil {
		return nil, fmt.Errorf("failed to create minio client: %w", err)
	}

	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()

	// Ensure buckets exist
	for _, bucket := range []string{inputBucket, outputBucket} {
		exists, err := client.BucketExists(ctx, bucket)
		if err != nil {
			return nil, fmt.Errorf("failed to check bucket %s: %w", bucket, err)
		}
		if !exists {
			if err := client.MakeBucket(ctx, bucket, minio.MakeBucketOptions{}); err != nil {
				return nil, fmt.Errorf("failed to create bucket %s: %w", bucket, err)
			}
		}
	}

	return &MinIOClient{
		client:       client,
		inputBucket:  inputBucket,
		outputBucket: outputBucket,
	}, nil
}

// StreamUpload uploads a file using streaming (memory-safe)
func (m *MinIOClient) StreamUpload(
	ctx context.Context,
	objectKey string,
	reader io.Reader,
	size int64,
	contentType string,
) error {
	opts := minio.PutObjectOptions{
		ContentType: contentType,
	}

	_, err := m.client.PutObject(ctx, m.inputBucket, objectKey, reader, size, opts)
	if err != nil {
		return fmt.Errorf("failed to upload object: %w", err)
	}

	return nil
}

// Download retrieves an object from input bucket
func (m *MinIOClient) Download(ctx context.Context, objectKey string) ([]byte, error) {
	obj, err := m.client.GetObject(ctx, m.inputBucket, objectKey, minio.GetObjectOptions{})
	if err != nil {
		return nil, fmt.Errorf("failed to get object: %w", err)
	}
	defer obj.Close()

	data, err := io.ReadAll(obj)
	if err != nil {
		return nil, fmt.Errorf("failed to read object: %w", err)
	}

	return data, nil
}

// UploadResult uploads processing result to output bucket
func (m *MinIOClient) UploadResult(
	ctx context.Context,
	objectKey string,
	data []byte,
	contentType string,
) error {
	opts := minio.PutObjectOptions{
		ContentType: contentType,
	}

	_, err := m.client.PutObject(
		ctx,
		m.outputBucket,
		objectKey,
		io.NopCloser(io.NewSectionReader(
			readerAt(data), 0, int64(len(data)),
		)),
		int64(len(data)),
		opts,
	)
	if err != nil {
		return fmt.Errorf("failed to upload result: %w", err)
	}

	return nil
}

// PresignDownload generates a presigned URL for downloading from output bucket
func (m *MinIOClient) PresignDownload(
	ctx context.Context,
	objectKey string,
	expirySeconds int,
) (string, error) {
	reqParams := make(url.Values)
	
	presignedURL, err := m.client.PresignedGetObject(
		ctx,
		m.outputBucket,
		objectKey,
		time.Duration(expirySeconds)*time.Second,
		reqParams,
	)
	if err != nil {
		return "", fmt.Errorf("failed to generate presigned URL: %w", err)
	}

	return presignedURL.String(), nil
}

// Delete removes an object from input bucket
func (m *MinIOClient) Delete(ctx context.Context, objectKey string) error {
	if err := m.client.RemoveObject(ctx, m.inputBucket, objectKey, minio.RemoveObjectOptions{}); err != nil {
		return fmt.Errorf("failed to delete object: %w", err)
	}
	return nil
}

// readerAt wraps a byte slice to implement io.ReaderAt
type readerAt []byte

func (r readerAt) ReadAt(p []byte, off int64) (n int, err error) {
	if off >= int64(len(r)) {
		return 0, io.EOF
	}
	n = copy(p, r[off:])
	if n < len(p) {
		err = io.EOF
	}
	return
}
