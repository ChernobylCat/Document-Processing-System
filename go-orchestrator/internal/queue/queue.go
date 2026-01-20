// Package queue provides Redis-based job queue operations.
package queue

import (
	"context"
	"encoding/json"
	"fmt"
	"time"

	"github.com/redis/go-redis/v9"

	"github.com/docustream/go-orchestrator/pkg/models"
)

const (
	// Queue keys
	pendingQueueKey    = "docustream:jobs:pending"
	processingQueueKey = "docustream:jobs:processing"
	jobsHashKey        = "docustream:jobs:data"
	resultsHashKey     = "docustream:jobs:results"
)

// RedisQueue handles job queue operations
type RedisQueue struct {
	client *redis.Client
}

// NewRedisQueue creates a new Redis queue client
func NewRedisQueue(redisURL string) (*RedisQueue, error) {
	opts, err := redis.ParseURL(redisURL)
	if err != nil {
		return nil, fmt.Errorf("invalid redis URL: %w", err)
	}

	client := redis.NewClient(opts)

	// Test connection
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()

	if err := client.Ping(ctx).Err(); err != nil {
		return nil, fmt.Errorf("redis connection failed: %w", err)
	}

	return &RedisQueue{client: client}, nil
}

// Push adds a job to the pending queue
func (q *RedisQueue) Push(ctx context.Context, job *models.ProcessingJob) error {
	// Serialize job
	jobData, err := json.Marshal(job)
	if err != nil {
		return fmt.Errorf("failed to marshal job: %w", err)
	}

	// Store job data in hash
	if err := q.client.HSet(ctx, jobsHashKey, job.ID, jobData).Err(); err != nil {
		return fmt.Errorf("failed to store job: %w", err)
	}

	// Push job ID to pending queue
	if err := q.client.LPush(ctx, pendingQueueKey, string(jobData)).Err(); err != nil {
		return fmt.Errorf("failed to queue job: %w", err)
	}

	return nil
}

// GetJob retrieves a job by ID
func (q *RedisQueue) GetJob(ctx context.Context, jobID string) (*models.ProcessingJob, error) {
	data, err := q.client.HGet(ctx, jobsHashKey, jobID).Result()
	if err == redis.Nil {
		return nil, fmt.Errorf("job not found")
	}
	if err != nil {
		return nil, fmt.Errorf("failed to get job: %w", err)
	}

	var job models.ProcessingJob
	if err := json.Unmarshal([]byte(data), &job); err != nil {
		return nil, fmt.Errorf("failed to unmarshal job: %w", err)
	}

	return &job, nil
}

// UpdateJob updates a job's data
func (q *RedisQueue) UpdateJob(ctx context.Context, job *models.ProcessingJob) error {
	job.UpdatedAt = time.Now().UTC()
	
	jobData, err := json.Marshal(job)
	if err != nil {
		return fmt.Errorf("failed to marshal job: %w", err)
	}

	if err := q.client.HSet(ctx, jobsHashKey, job.ID, jobData).Err(); err != nil {
		return fmt.Errorf("failed to update job: %w", err)
	}

	return nil
}

// CancelJob cancels a pending job
func (q *RedisQueue) CancelJob(ctx context.Context, jobID string) error {
	// Get job
	job, err := q.GetJob(ctx, jobID)
	if err != nil {
		return err
	}

	// Update status
	job.Status = models.JobStatusCancelled
	
	return q.UpdateJob(ctx, job)
}

// GetResult retrieves processing result
func (q *RedisQueue) GetResult(ctx context.Context, jobID string) (*models.ProcessingResult, error) {
	data, err := q.client.HGet(ctx, resultsHashKey, jobID).Result()
	if err == redis.Nil {
		return nil, fmt.Errorf("result not found")
	}
	if err != nil {
		return nil, fmt.Errorf("failed to get result: %w", err)
	}

	var result models.ProcessingResult
	if err := json.Unmarshal([]byte(data), &result); err != nil {
		return nil, fmt.Errorf("failed to unmarshal result: %w", err)
	}

	return &result, nil
}

// StoreResult stores processing result from worker
func (q *RedisQueue) StoreResult(ctx context.Context, result *models.ProcessingResult) error {
	data, err := json.Marshal(result)
	if err != nil {
		return fmt.Errorf("failed to marshal result: %w", err)
	}

	if err := q.client.HSet(ctx, resultsHashKey, result.JobID, data).Err(); err != nil {
		return fmt.Errorf("failed to store result: %w", err)
	}

	// Update job status
	job, err := q.GetJob(ctx, result.JobID)
	if err != nil {
		return err
	}

	now := time.Now().UTC()
	job.Status = models.JobStatusCompleted
	job.CompletedAt = &now
	job.PageCount = result.PageCount

	if result.Error != "" {
		job.Status = models.JobStatusFailed
		job.Error = result.Error
	}

	return q.UpdateJob(ctx, job)
}

// GetQueueLength returns the number of pending jobs
func (q *RedisQueue) GetQueueLength(ctx context.Context) (int64, error) {
	return q.client.LLen(ctx, pendingQueueKey).Result()
}

// Close closes the Redis connection
func (q *RedisQueue) Close() error {
	return q.client.Close()
}
