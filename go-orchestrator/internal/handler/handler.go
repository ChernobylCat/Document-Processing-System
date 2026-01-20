// Package handler provides HTTP request handlers.
package handler

import (
	"context"
	"fmt"
	"net/http"
	"time"

	"github.com/google/uuid"
	"github.com/labstack/echo/v4"
	"go.uber.org/zap"

	"github.com/docustream/go-orchestrator/internal/billing"
	"github.com/docustream/go-orchestrator/internal/queue"
	"github.com/docustream/go-orchestrator/internal/storage"
	"github.com/docustream/go-orchestrator/pkg/models"
)

const (
	// MaxFileSize is 1GB
	MaxFileSize = 1 << 30
	// StreamBufferSize is 32MB for streaming uploads
	StreamBufferSize = 32 << 20
)

// Handler contains all HTTP handlers
type Handler struct {
	storage *storage.MinIOClient
	queue   *queue.RedisQueue
	billing *billing.Service
	logger  *zap.SugaredLogger
}

// New creates a new Handler instance
func New(
	storage *storage.MinIOClient,
	queue *queue.RedisQueue,
	billing *billing.Service,
	logger *zap.SugaredLogger,
) *Handler {
	return &Handler{
		storage: storage,
		queue:   queue,
		billing: billing,
		logger:  logger,
	}
}

// AuthMiddleware validates API keys and extracts tenant ID
func (h *Handler) AuthMiddleware(next echo.HandlerFunc) echo.HandlerFunc {
	return func(c echo.Context) error {
		apiKey := c.Request().Header.Get("X-API-Key")
		if apiKey == "" {
			return c.JSON(http.StatusUnauthorized, models.ErrorResponse{
				Error: "Missing API key",
				Code:  "UNAUTHORIZED",
			})
		}

		// Validate API key and get tenant ID
		// In production, this would query a database or cache
		tenantID, err := h.billing.ValidateAPIKey(c.Request().Context(), apiKey)
		if err != nil {
			return c.JSON(http.StatusUnauthorized, models.ErrorResponse{
				Error: "Invalid API key",
				Code:  "UNAUTHORIZED",
			})
		}

		c.Set("tenant_id", tenantID)
		return next(c)
	}
}

// UploadDocument handles document upload and job creation
func (h *Handler) UploadDocument(c echo.Context) error {
	ctx := c.Request().Context()
	tenantID := c.Get("tenant_id").(string)

	// Validate Content-Length before reading
	if c.Request().ContentLength > MaxFileSize {
		return c.JSON(http.StatusRequestEntityTooLarge, models.ErrorResponse{
			Error: fmt.Sprintf("File too large. Maximum size is %d bytes", MaxFileSize),
			Code:  "FILE_TOO_LARGE",
		})
	}

	// Get uploaded file
	file, err := c.FormFile("document")
	if err != nil {
		return c.JSON(http.StatusBadRequest, models.ErrorResponse{
			Error: "Missing document file",
			Code:  "MISSING_FILE",
		})
	}

	// Check credits before processing
	estimatedPages := int(file.Size / 50000) // Rough estimate: 50KB per page
	if estimatedPages < 1 {
		estimatedPages = 1
	}

	hasCredits, err := h.billing.CheckCredits(ctx, tenantID, estimatedPages)
	if err != nil {
		h.logger.Errorw("Failed to check credits", "error", err)
		return c.JSON(http.StatusInternalServerError, models.ErrorResponse{
			Error: "Failed to check credits",
			Code:  "INTERNAL_ERROR",
		})
	}
	if !hasCredits {
		return c.JSON(http.StatusPaymentRequired, models.ErrorResponse{
			Error: "Insufficient credits",
			Code:  "INSUFFICIENT_CREDITS",
		})
	}

	// Open file for streaming
	src, err := file.Open()
	if err != nil {
		return c.JSON(http.StatusBadRequest, models.ErrorResponse{
			Error: "Failed to read file",
			Code:  "FILE_READ_ERROR",
		})
	}
	defer src.Close()

	// Generate job ID
	jobID := uuid.New().String()
	objectKey := fmt.Sprintf("%s/%s/%s", tenantID, jobID, file.Filename)

	// Stream upload to MinIO (never loads full file in memory)
	if err := h.storage.StreamUpload(ctx, objectKey, src, file.Size, file.Header.Get("Content-Type")); err != nil {
		h.logger.Errorw("Failed to upload to storage", "error", err)
		return c.JSON(http.StatusInternalServerError, models.ErrorResponse{
			Error: "Failed to store file",
			Code:  "STORAGE_ERROR",
		})
	}

	// Create job
	job := &models.ProcessingJob{
		ID:         jobID,
		TenantID:   tenantID,
		FileKey:    objectKey,
		FileName:   file.Filename,
		FileSize:   file.Size,
		Status:     models.JobStatusPending,
		WebhookURL: c.FormValue("webhook_url"),
		CreatedAt:  time.Now().UTC(),
		UpdatedAt:  time.Now().UTC(),
	}

	// Push to queue
	if err := h.queue.Push(ctx, job); err != nil {
		h.logger.Errorw("Failed to queue job", "error", err)
		return c.JSON(http.StatusInternalServerError, models.ErrorResponse{
			Error: "Failed to queue job",
			Code:  "QUEUE_ERROR",
		})
	}

	h.logger.Infow("Job created",
		"job_id", jobID,
		"tenant_id", tenantID,
		"file_name", file.Filename,
		"file_size", file.Size,
	)

	return c.JSON(http.StatusAccepted, map[string]interface{}{
		"job_id":     jobID,
		"status":     "pending",
		"created_at": job.CreatedAt,
	})
}

// GetJobStatus returns the current status of a job
func (h *Handler) GetJobStatus(c echo.Context) error {
	ctx := c.Request().Context()
	tenantID := c.Get("tenant_id").(string)
	jobID := c.Param("id")

	job, err := h.queue.GetJob(ctx, jobID)
	if err != nil {
		return c.JSON(http.StatusNotFound, models.ErrorResponse{
			Error: "Job not found",
			Code:  "NOT_FOUND",
		})
	}

	// Verify ownership
	if job.TenantID != tenantID {
		return c.JSON(http.StatusForbidden, models.ErrorResponse{
			Error: "Access denied",
			Code:  "FORBIDDEN",
		})
	}

	return c.JSON(http.StatusOK, models.JobStatusResponse{
		JobID:       job.ID,
		Status:      job.Status,
		FileName:    job.FileName,
		FileSize:    job.FileSize,
		PageCount:   job.PageCount,
		CreatedAt:   job.CreatedAt,
		CompletedAt: job.CompletedAt,
		Error:       job.Error,
	})
}

// GetJobResult returns the processing result with a presigned download URL
func (h *Handler) GetJobResult(c echo.Context) error {
	ctx := c.Request().Context()
	tenantID := c.Get("tenant_id").(string)
	jobID := c.Param("id")

	job, err := h.queue.GetJob(ctx, jobID)
	if err != nil {
		return c.JSON(http.StatusNotFound, models.ErrorResponse{
			Error: "Job not found",
			Code:  "NOT_FOUND",
		})
	}

	if job.TenantID != tenantID {
		return c.JSON(http.StatusForbidden, models.ErrorResponse{
			Error: "Access denied",
			Code:  "FORBIDDEN",
		})
	}

	if job.Status != models.JobStatusCompleted {
		return c.JSON(http.StatusConflict, models.ErrorResponse{
			Error: fmt.Sprintf("Job is %s, not completed", job.Status),
			Code:  "JOB_NOT_COMPLETE",
		})
	}

	// Get result and generate presigned URL
	result, err := h.queue.GetResult(ctx, jobID)
	if err != nil {
		return c.JSON(http.StatusInternalServerError, models.ErrorResponse{
			Error: "Failed to get result",
			Code:  "INTERNAL_ERROR",
		})
	}

	// Generate presigned URL valid for 1 hour
	presignedURL, err := h.storage.PresignDownload(ctx, result.OutputKey, 3600)
	if err != nil {
		return c.JSON(http.StatusInternalServerError, models.ErrorResponse{
			Error: "Failed to generate download URL",
			Code:  "INTERNAL_ERROR",
		})
	}

	return c.JSON(http.StatusOK, map[string]interface{}{
		"job_id":          result.JobID,
		"page_count":      result.PageCount,
		"chunk_count":     result.ChunkCount,
		"process_time_ms": result.ProcessTimeMs,
		"download_url":    presignedURL,
		"expires_in":      3600,
	})
}

// CancelJob cancels a pending job
func (h *Handler) CancelJob(c echo.Context) error {
	ctx := c.Request().Context()
	tenantID := c.Get("tenant_id").(string)
	jobID := c.Param("id")

	job, err := h.queue.GetJob(ctx, jobID)
	if err != nil {
		return c.JSON(http.StatusNotFound, models.ErrorResponse{
			Error: "Job not found",
			Code:  "NOT_FOUND",
		})
	}

	if job.TenantID != tenantID {
		return c.JSON(http.StatusForbidden, models.ErrorResponse{
			Error: "Access denied",
			Code:  "FORBIDDEN",
		})
	}

	if job.Status != models.JobStatusPending {
		return c.JSON(http.StatusConflict, models.ErrorResponse{
			Error: "Can only cancel pending jobs",
			Code:  "INVALID_STATE",
		})
	}

	if err := h.queue.CancelJob(ctx, jobID); err != nil {
		return c.JSON(http.StatusInternalServerError, models.ErrorResponse{
			Error: "Failed to cancel job",
			Code:  "INTERNAL_ERROR",
		})
	}

	return c.JSON(http.StatusOK, map[string]string{
		"job_id": jobID,
		"status": "cancelled",
	})
}

// GetCredits returns the tenant's credit balance
func (h *Handler) GetCredits(c echo.Context) error {
	ctx := c.Request().Context()
	tenantID := c.Get("tenant_id").(string)

	credits, used, err := h.billing.GetBalance(ctx, tenantID)
	if err != nil {
		return c.JSON(http.StatusInternalServerError, models.ErrorResponse{
			Error: "Failed to get credits",
			Code:  "INTERNAL_ERROR",
		})
	}

	return c.JSON(http.StatusOK, models.CreditsResponse{
		TenantID:      tenantID,
		Credits:       credits,
		UsedThisMonth: used,
	})
}

// GetUsage returns the tenant's usage history
func (h *Handler) GetUsage(c echo.Context) error {
	ctx := c.Request().Context()
	tenantID := c.Get("tenant_id").(string)

	records, err := h.billing.GetUsage(ctx, tenantID, 100)
	if err != nil {
		return c.JSON(http.StatusInternalServerError, models.ErrorResponse{
			Error: "Failed to get usage",
			Code:  "INTERNAL_ERROR",
		})
	}

	return c.JSON(http.StatusOK, map[string]interface{}{
		"tenant_id": tenantID,
		"records":   records,
	})
}
