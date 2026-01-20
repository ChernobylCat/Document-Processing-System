// Package models provides shared data structures.
package models

import "time"

// JobStatus represents the state of a processing job
type JobStatus string

const (
	JobStatusPending    JobStatus = "pending"
	JobStatusProcessing JobStatus = "processing"
	JobStatusCompleted  JobStatus = "completed"
	JobStatusFailed     JobStatus = "failed"
	JobStatusCancelled  JobStatus = "cancelled"
)

// ProcessingJob represents a document processing job
type ProcessingJob struct {
	ID          string            `json:"id"`
	TenantID    string            `json:"tenant_id"`
	FileKey     string            `json:"file_key"`
	FileName    string            `json:"file_name"`
	FileSize    int64             `json:"file_size"`
	PageCount   int               `json:"page_count,omitempty"`
	Status      JobStatus         `json:"status"`
	WebhookURL  string            `json:"webhook_url,omitempty"`
	CreatedAt   time.Time         `json:"created_at"`
	UpdatedAt   time.Time         `json:"updated_at"`
	CompletedAt *time.Time        `json:"completed_at,omitempty"`
	Error       string            `json:"error,omitempty"`
	Metadata    map[string]string `json:"metadata,omitempty"`
}

// ProcessingResult is returned by the Rust worker
type ProcessingResult struct {
	JobID         string `json:"job_id"`
	PageCount     int    `json:"page_count"`
	ChunkCount    int    `json:"chunk_count"`
	NodeCount     int    `json:"node_count"`
	OutputKey     string `json:"output_key"`
	ProcessTimeMs uint64 `json:"process_time_ms"`
	Error         string `json:"error,omitempty"`
}

// WebhookPayload is sent to the user's webhook URL
type WebhookPayload struct {
	JobID         string    `json:"job_id"`
	Status        JobStatus `json:"status"`
	PageCount     int       `json:"page_count"`
	ChunkCount    int       `json:"chunk_count"`
	ResultURL     string    `json:"result_url,omitempty"`
	ProcessTimeMs uint64    `json:"process_time_ms"`
	Error         string    `json:"error,omitempty"`
	Timestamp     time.Time `json:"timestamp"`
}

// UploadRequest is the expected request body for document upload
type UploadRequest struct {
	WebhookURL string            `json:"webhook_url" form:"webhook_url"`
	Metadata   map[string]string `json:"metadata" form:"metadata"`
}

// JobStatusResponse is returned when checking job status
type JobStatusResponse struct {
	JobID       string    `json:"job_id"`
	Status      JobStatus `json:"status"`
	FileName    string    `json:"file_name"`
	FileSize    int64     `json:"file_size"`
	PageCount   int       `json:"page_count,omitempty"`
	ChunkCount  int       `json:"chunk_count,omitempty"`
	CreatedAt   time.Time `json:"created_at"`
	CompletedAt *time.Time `json:"completed_at,omitempty"`
	Error       string    `json:"error,omitempty"`
}

// CreditsResponse shows the tenant's credit balance
type CreditsResponse struct {
	TenantID     string `json:"tenant_id"`
	Credits      int64  `json:"credits"`
	UsedThisMonth int64 `json:"used_this_month"`
}

// UsageRecord represents a single billing event
type UsageRecord struct {
	JobID     string    `json:"job_id"`
	PageCount int       `json:"page_count"`
	Timestamp time.Time `json:"timestamp"`
}

// ErrorResponse is returned for API errors
type ErrorResponse struct {
	Error   string `json:"error"`
	Code    string `json:"code,omitempty"`
	Details string `json:"details,omitempty"`
}
