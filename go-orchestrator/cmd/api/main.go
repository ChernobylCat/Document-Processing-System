// Package main provides the entry point for the DocuStream API server.
package main

import (
	"context"
	"log"
	"net/http"
	"os"
	"os/signal"
	"syscall"
	"time"

	"github.com/labstack/echo/v4"
	"github.com/labstack/echo/v4/middleware"
	"go.uber.org/zap"

	"github.com/docustream/go-orchestrator/internal/billing"
	"github.com/docustream/go-orchestrator/internal/config"
	"github.com/docustream/go-orchestrator/internal/handler"
	"github.com/docustream/go-orchestrator/internal/queue"
	"github.com/docustream/go-orchestrator/internal/storage"
)

func main() {
	// Load configuration
	cfg := config.Load()

	// Initialize logger
	logger, _ := zap.NewProduction()
	defer logger.Sync()
	sugar := logger.Sugar()

	// Initialize dependencies
	storageClient, err := storage.NewMinIOClient(
		cfg.MinIOEndpoint,
		cfg.MinIOAccessKey,
		cfg.MinIOSecretKey,
		cfg.InputBucket,
		cfg.OutputBucket,
	)
	if err != nil {
		log.Fatalf("Failed to initialize storage: %v", err)
	}

	jobQueue, err := queue.NewRedisQueue(cfg.RedisURL)
	if err != nil {
		log.Fatalf("Failed to initialize queue: %v", err)
	}

	billingService, err := billing.NewService(cfg.RedisURL)
	if err != nil {
		log.Fatalf("Failed to initialize billing: %v", err)
	}

	// Create handler
	h := handler.New(storageClient, jobQueue, billingService, sugar)

	// Setup Echo
	e := echo.New()
	e.HideBanner = true

	// Middleware
	e.Use(middleware.RequestID())
	e.Use(middleware.Recover())
	e.Use(middleware.CORSWithConfig(middleware.CORSConfig{
		AllowOrigins: []string{"*"},
		AllowMethods: []string{http.MethodGet, http.MethodPost, http.MethodDelete},
	}))
	e.Use(middleware.BodyLimit(cfg.MaxFileSize))

	// Request logging
	e.Use(func(next echo.HandlerFunc) echo.HandlerFunc {
		return func(c echo.Context) error {
			start := time.Now()
			err := next(c)
			sugar.Infow("request",
				"method", c.Request().Method,
				"path", c.Path(),
				"status", c.Response().Status,
				"latency", time.Since(start).String(),
			)
			return err
		}
	})

	// Routes
	api := e.Group("/api/v1")

	// Auth middleware for protected routes
	protected := api.Group("")
	protected.Use(h.AuthMiddleware)

	// Document processing endpoints
	protected.POST("/documents", h.UploadDocument)
	protected.GET("/documents/:id", h.GetJobStatus)
	protected.GET("/documents/:id/result", h.GetJobResult)
	protected.DELETE("/documents/:id", h.CancelJob)

	// Billing endpoints
	protected.GET("/billing/credits", h.GetCredits)
	protected.GET("/billing/usage", h.GetUsage)

	// Health check
	e.GET("/health", func(c echo.Context) error {
		return c.JSON(http.StatusOK, map[string]string{
			"status": "healthy",
			"time":   time.Now().UTC().Format(time.RFC3339),
		})
	})

	// Graceful shutdown
	go func() {
		if err := e.Start(":" + cfg.Port); err != nil && err != http.ErrServerClosed {
			log.Fatalf("Server error: %v", err)
		}
	}()

	sugar.Infow("Server started", "port", cfg.Port)

	quit := make(chan os.Signal, 1)
	signal.Notify(quit, syscall.SIGINT, syscall.SIGTERM)
	<-quit

	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()

	if err := e.Shutdown(ctx); err != nil {
		sugar.Errorw("Shutdown error", "error", err)
	}
	sugar.Info("Server stopped")
}
