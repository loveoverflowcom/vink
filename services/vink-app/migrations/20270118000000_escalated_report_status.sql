-- Keep the existing id index for unfiltered and legacy clients.
CREATE INDEX user_reports_escalated_status_queue ON user_reports (status, id DESC)
WHERE escalated_at IS NOT NULL;
