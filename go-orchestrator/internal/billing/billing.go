// Package billing provides credit management and usage tracking.
package billing

import (
	"context"
	"encoding/json"
	"fmt"
	"strconv"
	"time"

	"github.com/redis/go-redis/v9"

	"github.com/docustream/go-orchestrator/pkg/models"
)

const (
	// Redis key prefixes
	creditsKeyPrefix = "docustream:credits:"
	usageKeyPrefix   = "docustream:usage:"
	apiKeysHashKey   = "docustream:apikeys"
)

// DeductCreditsScript is a Lua script for atomic credit deduction
// Returns -1 if insufficient credits, otherwise returns remaining credits
const DeductCreditsScript = `
local current = redis.call('GET', KEYS[1])
if not current or tonumber(current) < tonumber(ARGV[1]) then
    return -1
end
return redis.call('DECRBY', KEYS[1], ARGV[1])
`

// Service handles billing operations
type Service struct {
	client *redis.Client
	script *redis.Script
}

// NewService creates a new billing service
func NewService(redisURL string) (*Service, error) {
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

	return &Service{
		client: client,
		script: redis.NewScript(DeductCreditsScript),
	}, nil
}

// ValidateAPIKey validates an API key and returns the tenant ID
func (s *Service) ValidateAPIKey(ctx context.Context, apiKey string) (string, error) {
	// In production, this would check against a database
	// For demo, we use Redis hash
	tenantID, err := s.client.HGet(ctx, apiKeysHashKey, apiKey).Result()
	if err == redis.Nil {
		return "", fmt.Errorf("invalid API key")
	}
	if err != nil {
		return "", fmt.Errorf("failed to validate API key: %w", err)
	}

	return tenantID, nil
}

// RegisterAPIKey registers a new API key for a tenant (admin use)
func (s *Service) RegisterAPIKey(ctx context.Context, apiKey, tenantID string) error {
	return s.client.HSet(ctx, apiKeysHashKey, apiKey, tenantID).Err()
}

// CheckCredits verifies if tenant has enough credits
func (s *Service) CheckCredits(ctx context.Context, tenantID string, requiredPages int) (bool, error) {
	key := creditsKeyPrefix + tenantID
	
	credits, err := s.client.Get(ctx, key).Int64()
	if err == redis.Nil {
		// No credits set, default to 0
		return false, nil
	}
	if err != nil {
		return false, fmt.Errorf("failed to get credits: %w", err)
	}

	return credits >= int64(requiredPages), nil
}

// DeductCredits atomically deducts credits for processed pages
// Returns error if insufficient credits
func (s *Service) DeductCredits(ctx context.Context, tenantID string, pages int) error {
	key := creditsKeyPrefix + tenantID

	result, err := s.script.Run(ctx, s.client, []string{key}, pages).Int()
	if err != nil {
		return fmt.Errorf("failed to deduct credits: %w", err)
	}

	if result < 0 {
		return fmt.Errorf("insufficient credits")
	}

	// Record usage
	if err := s.recordUsage(ctx, tenantID, "", pages); err != nil {
		// Log but don't fail the deduction
		fmt.Printf("Warning: failed to record usage: %v\n", err)
	}

	return nil
}

// AddCredits adds credits to a tenant's balance
func (s *Service) AddCredits(ctx context.Context, tenantID string, credits int64) error {
	key := creditsKeyPrefix + tenantID
	return s.client.IncrBy(ctx, key, credits).Err()
}

// SetCredits sets a tenant's credit balance
func (s *Service) SetCredits(ctx context.Context, tenantID string, credits int64) error {
	key := creditsKeyPrefix + tenantID
	return s.client.Set(ctx, key, credits, 0).Err()
}

// GetBalance returns current credits and monthly usage
func (s *Service) GetBalance(ctx context.Context, tenantID string) (credits, usedThisMonth int64, err error) {
	key := creditsKeyPrefix + tenantID

	credits, err = s.client.Get(ctx, key).Int64()
	if err == redis.Nil {
		credits = 0
		err = nil
	} else if err != nil {
		return 0, 0, fmt.Errorf("failed to get credits: %w", err)
	}

	// Get monthly usage
	usageKey := fmt.Sprintf("%s%s:%s", usageKeyPrefix, tenantID, time.Now().Format("2006-01"))
	usedThisMonth, err = s.client.Get(ctx, usageKey).Int64()
	if err == redis.Nil {
		usedThisMonth = 0
		err = nil
	} else if err != nil {
		return credits, 0, fmt.Errorf("failed to get usage: %w", err)
	}

	return credits, usedThisMonth, nil
}

// recordUsage records a usage event
func (s *Service) recordUsage(ctx context.Context, tenantID, jobID string, pages int) error {
	// Increment monthly counter
	monthKey := fmt.Sprintf("%s%s:%s", usageKeyPrefix, tenantID, time.Now().Format("2006-01"))
	if err := s.client.IncrBy(ctx, monthKey, int64(pages)).Err(); err != nil {
		return err
	}

	// Set expiry for monthly counter (35 days to ensure it covers the month)
	s.client.Expire(ctx, monthKey, 35*24*time.Hour)

	// Store individual record
	record := models.UsageRecord{
		JobID:     jobID,
		PageCount: pages,
		Timestamp: time.Now().UTC(),
	}

	data, _ := json.Marshal(record)
	listKey := fmt.Sprintf("%s%s:records", usageKeyPrefix, tenantID)
	
	// Push to list and trim to last 1000 records
	pipe := s.client.Pipeline()
	pipe.LPush(ctx, listKey, data)
	pipe.LTrim(ctx, listKey, 0, 999)
	_, err := pipe.Exec(ctx)

	return err
}

// GetUsage returns recent usage records
func (s *Service) GetUsage(ctx context.Context, tenantID string, limit int64) ([]models.UsageRecord, error) {
	listKey := fmt.Sprintf("%s%s:records", usageKeyPrefix, tenantID)

	data, err := s.client.LRange(ctx, listKey, 0, limit-1).Result()
	if err != nil {
		return nil, fmt.Errorf("failed to get usage records: %w", err)
	}

	records := make([]models.UsageRecord, 0, len(data))
	for _, d := range data {
		var record models.UsageRecord
		if err := json.Unmarshal([]byte(d), &record); err != nil {
			continue
		}
		records = append(records, record)
	}

	return records, nil
}

// Close closes the Redis connection
func (s *Service) Close() error {
	return s.client.Close()
}
