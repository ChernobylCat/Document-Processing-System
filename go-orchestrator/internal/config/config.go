// Package config provides configuration loading from environment variables.
package config

import (
	"os"
)

// Config holds all application configuration
type Config struct {
	Port           string
	RedisURL       string
	MinIOEndpoint  string
	MinIOAccessKey string
	MinIOSecretKey string
	InputBucket    string
	OutputBucket   string
	MaxFileSize    string
	APIKeyHeader   string
}

// Load reads configuration from environment variables
func Load() *Config {
	return &Config{
		Port:           getEnv("PORT", "8080"),
		RedisURL:       getEnv("REDIS_URL", "redis://localhost:6379"),
		MinIOEndpoint:  getEnv("MINIO_ENDPOINT", "localhost:9000"),
		MinIOAccessKey: getEnv("MINIO_ACCESS_KEY", "minioadmin"),
		MinIOSecretKey: getEnv("MINIO_SECRET_KEY", "minioadmin"),
		InputBucket:    getEnv("INPUT_BUCKET", "docustream-input"),
		OutputBucket:   getEnv("OUTPUT_BUCKET", "docustream-output"),
		MaxFileSize:    getEnv("MAX_FILE_SIZE", "1G"),
		APIKeyHeader:   getEnv("API_KEY_HEADER", "X-API-Key"),
	}
}

func getEnv(key, defaultValue string) string {
	if value := os.Getenv(key); value != "" {
		return value
	}
	return defaultValue
}
